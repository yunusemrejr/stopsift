#include "stopsift_core.h"

#include <math.h>

static int distribution(const double *p, size_t n) {
    double total = 0.0;
    size_t i;
    for (i = 0; i < n; ++i) {
        if (!isfinite(p[i]) || p[i] < 0.0 || p[i] > 1.0) return 0;
        total += p[i];
    }
    return fabs(total - 1.0) <= 1e-9;
}

int sift_filter_init(sift_filter *filter, const sift_model *model) {
    size_t i;
    if (!filter || !model || model->states < 1 || model->states > SIFT_MAX_STATES ||
        !distribution(model->initial, model->states)) return SIFT_INVALID;
    for (i = 0; i < model->states; ++i) {
        if (!isfinite(model->mean[i]) || !isfinite(model->variance[i]) ||
            model->variance[i] <= 0.0 ||
            !distribution(model->transition[i], model->states)) return SIFT_INVALID;
    }
    filter->model = *model;
    for (i = 0; i < SIFT_MAX_STATES; ++i) filter->probability[i] = 0.0;
    filter->started = 0;
    return SIFT_OK;
}

int sift_filter_push(sift_filter *filter, double sample, size_t *state, double *probability) {
    double logp[SIFT_MAX_STATES], p[SIFT_MAX_STATES];
    double maximum = -INFINITY, total = 0.0;
    size_t i, j, best = 0, n;
    if (!filter || !state || !probability || !isfinite(sample)) return SIFT_INVALID;
    n = filter->model.states;
    if (n < 1 || n > SIFT_MAX_STATES) return SIFT_INVALID;
    for (i = 0; i < n; ++i) {
        double prior = filter->started ? 0.0 : filter->model.initial[i];
        double delta = sample - filter->model.mean[i];
        if (filter->started) {
            for (j = 0; j < n; ++j) prior += filter->probability[j] * filter->model.transition[j][i];
        }
        logp[i] = prior > 0.0 ? log(prior) - 0.5 * (log(filter->model.variance[i]) +
                    delta / filter->model.variance[i] * delta) : -INFINITY;
        if (logp[i] > maximum) maximum = logp[i];
    }
    if (!isfinite(maximum)) return SIFT_NUMERIC;
    for (i = 0; i < n; ++i) { p[i] = exp(logp[i] - maximum); total += p[i]; }
    if (!isfinite(total) || total <= 0.0) return SIFT_NUMERIC;
    for (i = 0; i < n; ++i) {
        filter->probability[i] = p[i] / total;
        if (filter->probability[i] > filter->probability[best]) best = i;
    }
    filter->started = 1;
    *state = best;
    *probability = filter->probability[best];
    return SIFT_OK;
}
