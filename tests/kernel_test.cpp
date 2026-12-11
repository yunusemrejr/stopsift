#include "../ml/stopsift_ml.h"
#include <algorithm>
#include <cassert>
#include <cmath>
#include <cstdio>
#include <limits>
#include <random>
#include <vector>

static std::vector<double> sampled(const std::vector<double> &data) {
    constexpr size_t count = 200000;
    if (data.size() <= count)
        return data;
    std::vector<double> x(count);
    size_t q = (data.size() - 1) / (count - 1), r = (data.size() - 1) % (count - 1);
    for (size_t t = 0; t < count; ++t)
        x[t] = data[t * q + (t * r) / (count - 1)];
    return x;
}

// Independent scaled forward pass, scored as the BIC of the library.
static double forward_bic(const sift_model &m, const std::vector<double> &x) {
    double p[4] = {}, loglike = 0;
    for (size_t t = 0; t < x.size(); ++t) {
        double next[4] = {}, norm = 0;
        for (size_t j = 0; j < m.states; ++j) {
            double prior = t ? 0 : m.initial[j];
            if (t)
                for (size_t i = 0; i < m.states; ++i)
                    prior += p[i] * m.transition[i][j];
            double d = x[t] - m.mean[j];
            next[j] = prior * std::exp(-0.5 * d * d / m.variance[j]) /
                      std::sqrt(6.283185307179586 * m.variance[j]);
            norm += next[j];
        }
        assert(norm > 0);
        loglike += std::log(norm);
        for (size_t j = 0; j < m.states; ++j)
            p[j] = next[j] / norm;
    }
    size_t k = m.states;
    return -2 * loglike +
           static_cast<double>(k * k + 2 * k - 1) * std::log(static_cast<double>(x.size()));
}

// Four levels; the two heavy ones (95 and 100) are close, the two light ones
// (0 and 50) are real.
static std::vector<double> light_pair_data() {
    std::mt19937 rng(8);
    std::normal_distribution<double> noise(0, 0.5);
    std::vector<double> x;
    for (int round = 0; round < 18; ++round) {
        const double light = round % 2 ? 50.0 : 0.0;
        for (int i = 0; i < 5000; ++i)
            x.push_back(95 + noise(rng));
        for (int i = 0; i < 5000; ++i)
            x.push_back(100 + noise(rng));
        for (int i = 0; i < 60; ++i)
            x.push_back(light + noise(rng));
    }
    assert(x.size() <= 200000);
    return x;
}

// Refitting from scratch with one state fewer would join the light pair;
// merging the close pair must keep all three real levels.
static void merge_keeps_real_states() {
    std::vector<double> x = light_pair_data();
    sift_model m{};
    sift_fit_info info{};
    int status = sift_fit(x.data(), x.size(), 0, &m, &info);
    std::printf("merge test: BIC states %zu final %zu, means", info.bic_states, info.final_states);
    for (size_t j = 0; j < m.states; ++j)
        std::printf(" %.2f", m.mean[j]);
    std::puts("");
    assert(status == SIFT_OK && info.bic_states == 4 && m.states == 3);
    bool zero = false, fifty = false, merged = false;
    for (size_t j = 0; j < 3; ++j) {
        zero |= std::abs(m.mean[j]) < 3;
        fifty |= std::abs(m.mean[j] - 50) < 3;
        merged |= std::abs(m.mean[j] - 97.5) < 3;
    }
    assert(zero && fifty && merged);
}

// Three states forced on two overlapping levels: Baum-Welch reaches its
// 100-update cap, and the reported BIC must score the returned parameters.
static void score_matches_returned_parameters() {
    std::mt19937 rng(115);
    std::normal_distribution<double> noise(0, 1);
    std::vector<double> x(4000);
    for (size_t t = 0; t < x.size(); ++t)
        x[t] = static_cast<double>((t / 100) % 2) + noise(rng);
    sift_model m{};
    sift_fit_info info{};
    assert(sift_fit(x.data(), x.size(), 3, &m, &info) == SIFT_OK && m.states == 3);
    double calculated = forward_bic(m, x);
    std::printf("cap test: BIC %.6f independent %.6f\n", info.bic, calculated);
    assert(std::abs(calculated - info.bic) < 1e-6);
}

static void exhaustive_checks() {
    std::mt19937 rng(392);
    std::uniform_real_distribution<double> dist(-1.5, 1.5);
    for (size_t k = 2; k <= 3; ++k)
        for (size_t n = 1; n <= 8; ++n) {
            sift_model m{};
            m.states = k;
            for (size_t i = 0; i < k; ++i) {
                m.initial[i] = 1.0 / k;
                m.mean[i] = static_cast<double>(i);
                m.variance[i] = 1;
                for (size_t j = 0; j < k; ++j)
                    m.transition[i][j] = i == j ? 0.8 : 0.2 / (k - 1);
            }
            std::vector<double> x(n);
            for (double &v : x)
                v = dist(rng);
            size_t paths = 1;
            for (size_t t = 0; t < n; ++t)
                paths *= k;
            double best = -std::numeric_limits<double>::infinity();
            std::vector<unsigned char> expected(n), got(n);
            double marg[3] = {}, total = 0;
            for (size_t code = 0; code < paths; ++code) {
                size_t z = code;
                double score = 0;
                unsigned char path[8] = {};
                for (size_t t = 0; t < n; ++t) {
                    path[t] = static_cast<unsigned char>(z % k);
                    z /= k;
                    double p = t ? m.transition[path[t - 1]][path[t]] : m.initial[path[t]];
                    double d = x[t] - m.mean[path[t]];
                    score += std::log(p) - 0.5 * d * d;
                }
                if (score > best) {
                    best = score;
                    std::copy(path, path + n, expected.begin());
                }
                double p = std::exp(score);
                total += p;
                marg[path[n - 1]] += p;
            }
            assert(sift_decode(&m, x.data(), n, got.data(), got.size()) == SIFT_OK &&
                   got == expected);
            sift_filter f{};
            assert(sift_filter_init(&f, &m) == SIFT_OK);
            size_t state = 0;
            double probability = 0;
            for (double v : x)
                assert(sift_filter_push(&f, v, &state, &probability) == SIFT_OK);
            for (size_t j = 0; j < k; ++j)
                assert(std::abs(f.probability[j] - marg[j] / total) < 1e-10);
        }
    std::puts("exhaustive Viterbi and filtering passed (K=2..3, length=1..8)");
}

static void overlap_checks() {
    std::mt19937 rng(115);
    std::normal_distribution<double> noise(0, 1);
    sift_model m{};
    m.states = 2;
    m.initial[0] = m.initial[1] = 0.5;
    m.mean[0] = 0;
    m.mean[1] = 1;
    m.variance[0] = m.variance[1] = 1;
    m.transition[0][0] = m.transition[1][1] = 0.99;
    m.transition[0][1] = m.transition[1][0] = 0.01;
    constexpr size_t n = 4000;
    std::vector<double> x(n);
    std::vector<unsigned char> truth(n), decoded(n);
    for (size_t t = 0; t < n; ++t) {
        truth[t] = static_cast<unsigned char>((t / 100) % 2);
        x[t] = truth[t] + noise(rng);
    }
    assert(sift_decode(&m, x.data(), n, decoded.data(), n) == SIFT_OK);
    size_t v = 0, nearest = 0;
    for (size_t t = 0; t < n; ++t) {
        v += decoded[t] == truth[t];
        nearest += (x[t] > 0.5) == truth[t];
    }
    std::printf("overlap Viterbi %zu/%zu nearest %zu/%zu\n", v, n, nearest, n);
    assert(v > nearest + n / 10);
    sift_model fit{};
    sift_fit_info info{};
    assert(sift_fit(x.data(), n, 2, &fit, &info) == SIFT_OK);
    std::printf("overlap fitted self-transitions %.4f %.4f planted 0.9900\n", fit.transition[0][0],
                fit.transition[1][1]);
    assert(std::abs(fit.transition[0][0] - 0.99) < 0.01 &&
           std::abs(fit.transition[1][1] - 0.99) < 0.01);
}

int main() {
    exhaustive_checks();
    overlap_checks();
    merge_keeps_real_states();
    score_matches_returned_parameters();
    std::setbuf(stdout, nullptr);
    constexpr size_t day = 86400, n = 3 * day, gap_begin = day + 20 * 3600,
                     gap_end = gap_begin + 1200;
    std::mt19937 rng(73);
    std::normal_distribution<double> noise(0.0, 0.18);
    std::vector<double> raw(n), filtered(n);
    std::vector<int> truth(n);
    size_t planted_micro = 0;
    for (size_t d = 0; d < 3; ++d) {
        for (size_t h = 0; h < day; ++h) {
            size_t t = d * day + h;
            truth[t] = h < 7 * 3600 ? 0 : (h < 8 * 3600 ? 1 : 2);
        }
        size_t count = d == 0 ? 13 : 12;
        for (size_t j = 0; j < count; ++j) {
            size_t start = d * day + 8 * 3600 + 900 + j * 4000;
            size_t len = j == 12 ? 240 : 8 + j * 19;
            std::fill(truth.begin() + start, truth.begin() + start + len, 1);
            ++planted_micro;
        }
    }
    // The two overnight off periods and this interruption are the three long stops.
    std::fill(truth.begin() + 8 * 3600 + 2800, truth.begin() + 8 * 3600 + 3220, 1);
    for (size_t t = 0; t < n; ++t) {
        size_t h = t % day;
        double period = (t / day == 1 && h >= 12 * 3600 && h < 14 * 3600) ? 16.0 : 14.0;
        double base =
            truth[t] == 0
                ? 0.1
                : (truth[t] == 1 ? 2.0 : 11.0 + 0.5 * std::sin(6.283185307179586 * t / period));
        raw[t] = base + noise(rng);
    }
    // Median filter each contiguous data segment independently.
    for (size_t t = 0; t < n; ++t) {
        if (t >= gap_begin && t < gap_end)
            continue;
        size_t left = t < gap_begin ? 0 : gap_end, right = t < gap_begin ? gap_begin : n;
        double window[5];
        size_t count = 0;
        for (int j = -2; j <= 2; ++j) {
            if (j < 0 && t < left + static_cast<size_t>(-j))
                continue;
            size_t p = j < 0 ? t - static_cast<size_t>(-j) : t + static_cast<size_t>(j);
            if (p < right)
                window[count++] = raw[p];
        }
        std::sort(window, window + count);
        filtered[t] = window[count / 2];
    }
    std::vector<double> data;
    data.reserve(n - 1200);
    for (size_t t = 0; t < n; ++t)
        if (t < gap_begin || t >= gap_end)
            data.push_back(filtered[t]);
    assert(data.size() == n - 1200 && planted_micro == 37);
    sift_model model{};
    sift_fit_info info{};
    int status = sift_fit(data.data(), data.size(), 0, &model, &info);
    std::printf("fit status %d BIC states %zu final %zu span %.3f\n", status, info.bic_states,
                info.final_states, info.span);
    assert(status == SIFT_OK && model.states == 3 && info.final_states == 3);
    for (size_t j = 0; j < model.states; ++j)
        std::printf("state %zu mean %.6f variance %.6f\n", j, model.mean[j], model.variance[j]);
    {
        std::vector<double> shifted = data;
        for (double &v : shifted)
            v += 1e6;
        sift_model sm{};
        sift_fit_info si{};
        assert(sift_fit(shifted.data(), shifted.size(), 0, &sm, &si) == SIFT_OK);
        assert(sm.states == model.states);
        for (size_t j = 0; j < model.states; ++j) {
            assert(std::abs((sm.mean[j] - 1e6) - model.mean[j]) < 1e-5);
            assert(std::abs(sm.variance[j] - model.variance[j]) < 1e-5);
        }
        std::vector<unsigned char> a(data.size()), b(data.size());
        assert(sift_decode(&model, data.data(), data.size(), a.data(), a.size()) == SIFT_OK);
        assert(sift_decode(&sm, shifted.data(), shifted.size(), b.data(), b.size()) == SIFT_OK &&
               a == b);
        std::puts("offset 1e6 states and variances matched");
    }
    std::vector<unsigned char> states(n, 255);
    assert(sift_decode(&model, filtered.data(), gap_begin, states.data(), gap_begin) == SIFT_OK);
    assert(sift_decode(&model, filtered.data() + gap_end, n - gap_end, states.data() + gap_end,
                       n - gap_end) == SIFT_OK);
    assert(sift_merge_dwell(states.data(), gap_begin, 3) == SIFT_OK);
    assert(sift_merge_dwell(states.data() + gap_end, n - gap_end, 3) == SIFT_OK);
    size_t runstate = 0;
    for (size_t i = 1; i < model.states; ++i)
        if (model.mean[i] > model.mean[runstate])
            runstate = i;
    size_t actual = 0, planted = 0, micro = 0, longer = 0;
    size_t correct[3] = {}, totals[3] = {};
    size_t order[3] = {0, 1, 2};
    std::sort(order, order + 3, [&](size_t a, size_t b) { return model.mean[a] < model.mean[b]; });
    for (size_t t = 0; t < n; ++t)
        if (t < gap_begin || t >= gap_end) {
            actual += states[t] == runstate;
            planted += truth[t] == 2;
            ++totals[truth[t]];
            correct[truth[t]] += states[t] == order[truth[t]];
        } else
            assert(states[t] == 255);
    for (size_t j = 0; j < 3; ++j) {
        std::printf("state %zu correct %zu/%zu\n", j, correct[j], totals[j]);
        assert(correct[j] * 100 >= totals[j] * 99);
    }
    for (size_t segment = 0; segment < 2; ++segment) {
        size_t left = segment ? gap_end : 0, right = segment ? n : gap_begin;
        for (size_t i = left + 1; i < right;) {
            if (states[i] == runstate) {
                ++i;
                continue;
            }
            size_t begin = i;
            while (i < right && states[i] != runstate)
                ++i;
            if (states[begin - 1] == runstate && i < right && states[i] == runstate) {
                if (i - begin < 300)
                    ++micro;
                else
                    ++longer;
            }
        }
    }
    double share = 100.0 * actual / data.size(), target = 100.0 * planted / data.size();
    std::printf("running %.4f%% planted %.4f%%; micro %zu/37 long %zu/3; gap excluded %zu/%zu s\n",
                share, target, micro, longer, n - data.size(), gap_end - gap_begin);
    assert(std::abs(share - target) < 1.0 && micro >= 35 && micro <= 39 && longer == 3);
    double c = 0, slow = 0;
    assert(sift_cycle(filtered.data() + 12 * 3600, 1800, 1, 100, &c) == SIFT_OK);
    assert(sift_cycle(filtered.data() + day + 12 * 3600, 1800, 1, 100, &slow) == SIFT_OK);
    std::printf("cycle normal %.4f/14 s slow %.4f/16 s flagged %s\n", c, slow,
                std::abs(slow - c) > 0.05 * c ? "yes" : "no");
    assert(std::abs(c - 14) < 0.3 && std::abs(slow - 16) < 0.3 && std::abs(slow - c) > 0.05 * c);
    std::vector<double> hours(72, 0), available;
    for (size_t hour = 0; hour < 72; ++hour) {
        std::vector<double> running;
        for (size_t t = hour * 3600; t < (hour + 1) * 3600; ++t)
            if (states[t] == runstate)
                running.push_back(filtered[t]);
        if (running.size() > 1000 &&
            sift_cycle(running.data(), running.size(), 1, 100, &hours[hour]) == SIFT_OK)
            available.push_back(hours[hour]);
    }
    assert(!available.empty());
    std::sort(available.begin(), available.end());
    double median = available[available.size() / 2];
    size_t flagged = 0;
    for (size_t hour = 0; hour < 72; ++hour) {
        bool flag = hours[hour] > 0 && std::abs(hours[hour] - median) > 0.05 * median;
        if (flag)
            ++flagged;
        if (hour == 36 || hour == 37)
            assert(flag);
    }
    std::printf("hourly cycles median %.4f s, flagged %zu hours including both slow hours\n",
                median, flagged);
    {
        sift_model m{};
        m.states = 2;
        m.initial[0] = 1;
        m.transition[0][0] = 1;
        m.transition[1][1] = 1;
        m.mean[0] = 0;
        m.mean[1] = 1;
        m.variance[0] = m.variance[1] = 1;
        double sample = 100;
        unsigned char decoded = 255;
        assert(sift_decode(&m, &sample, 1, &decoded, 0) == SIFT_INVALID && decoded == 255);
        assert(sift_decode(&m, &sample, 1, &decoded, 1) == SIFT_OK && decoded == 0);
        m.initial[0] = 0;
        m.initial[1] = 1;
        assert(sift_decode(&m, &sample, 1, &decoded, 1) == SIFT_OK && decoded == 1);
        m.initial[0] = m.initial[1] = 0.5;
        assert(sift_decode(&m, &sample, 1, &decoded, 1) == SIFT_OK && decoded == 1);
        m.initial[0] = 1;
        m.initial[1] = 0;
        double observations[2] = {0, 100};
        unsigned char path[2] = {255, 255};
        assert(sift_decode(&m, observations, 2, path, 2) == SIFT_OK && path[0] == 0 &&
               path[1] == 0);
    }
    sift_filter f{};
    size_t state = 0;
    double probability = 0;
    assert(sift_filter_init(&f, &model) == SIFT_OK);
    assert(sift_filter_push(&f, 0.1, &state, &probability) == SIFT_OK);
    assert(sift_filter_push(&f, 2, &state, &probability) == SIFT_OK);
    assert(sift_filter_push(&f, 11, &state, &probability) == SIFT_OK && state == runstate &&
           probability > 0.99);
    assert(sift_filter_push(&f, std::numeric_limits<double>::quiet_NaN(), &state, &probability) ==
           SIFT_INVALID);
    sift_model forced{};
    sift_fit_info forced_info{};
    assert(sift_fit(data.data(), data.size(), 4, &forced, &forced_info) == SIFT_OK);
    assert(forced.states == 4 && forced_info.bic_states == 4 && forced_info.final_states == 4 &&
           forced_info.forced_states_close);
    {
        double calculated = forward_bic(forced, sampled(data));
        std::printf("independent final-model BIC difference %.8g\n",
                    std::abs(calculated - forced_info.bic));
        assert(std::abs(calculated - forced_info.bic) < 1e-5);
    }
    assert(sift_fit(data.data(), data.size(), 2, &forced, &forced_info) == SIFT_OK);
    assert(forced.states == 2 && forced_info.bic_states == 4 && forced_info.final_states == 2);
    double one = 1, bad[2] = {0, std::numeric_limits<double>::infinity()},
           flat[5] = {0, 0, 0, 0, 0};
    assert(sift_fit(nullptr, 0, 0, &model, &info) == SIFT_INVALID);
    assert(sift_fit(&one, 1, 0, &model, &info) == SIFT_INVALID);
    assert(sift_fit(bad, 2, 0, &model, &info) == SIFT_INVALID);
    bad[1] = std::numeric_limits<double>::quiet_NaN();
    assert(sift_fit(bad, 2, 0, &model, &info) == SIFT_INVALID);
    assert(sift_fit(flat, 5, 0, &model, &info) == SIFT_NUMERIC);
    for (double &v : flat)
        v = 3;
    assert(sift_fit(flat, 5, 0, &model, &info) == SIFT_NUMERIC);
    assert(sift_cycle(flat, 5, 1, 3, &c) == SIFT_NUMERIC);
    std::vector<double> huge(1000000, 0);
    assert(sift_fit(huge.data(), huge.size(), 0, &model, &info) == SIFT_NUMERIC);
    unsigned char short_states[] = {0, 1, 0, 1, 0};
    assert(sift_merge_dwell(short_states, 5, 2) == SIFT_OK);
    std::puts("hostile inputs and forced states passed");
    std::puts("kernel tests passed");
}
