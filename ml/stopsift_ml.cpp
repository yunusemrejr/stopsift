#include "stopsift_ml.h"
#include <algorithm>
#include <cmath>
#include <limits>
#include <new>
#include <vector>

namespace {
constexpr double tiny = 1e-300;
bool valid(const double *x, size_t n) {
    if (!x || n < 2) return false;
    for (size_t i=0;i<n;++i) if (!std::isfinite(x[i])) return false;
    return true;
}
double log_emit(double x, double mean, double var) {
    double z=(x-mean)/std::sqrt(var);
    return -0.5*(std::log(6.2831853071795864769)+std::log(var)+z*z);
}
double log_prob(double p) { return p>0 ? std::log(p) : -std::numeric_limits<double>::infinity(); }
double log_add(double a, double b) {
    if (a < b) std::swap(a,b);
    return std::isinf(a) && a<0 ? a : a+std::log1p(std::exp(b-a));
}
bool train(const std::vector<double>& x, size_t k, double floor_var, sift_model& m, double& likelihood, double *posterior_weights) {
    const size_t n=x.size();
    std::vector<double> sorted=x;
    std::sort(sorted.begin(),sorted.end());
    if (sorted.front()==sorted.back()) return false;
    if(m.states!=k) {
    m={}; m.states=k;
    // Split the cluster with the greatest reduction in squared error.
    std::vector<double> ps(n+1), ps2(n+1);
    for(size_t i=0;i<n;++i) {
        double v=sorted[i]-sorted.front();
        ps[i+1]=ps[i]+v; ps2[i+1]=ps2[i]+v*v;
    }
    auto error = [&](size_t a,size_t b) {
        double sum=ps[b]-ps[a];
        return ps2[b]-ps2[a]-sum*sum/static_cast<double>(b-a);
    };
    size_t bounds[5]={0,n,0,0,0}; size_t groups=1;
    while(groups<k) {
        double best=-1; size_t group=0, split=0;
        for(size_t g=0;g<groups;++g) {
            size_t a=bounds[g], b=bounds[g+1];
            double whole=error(a,b);
            for(size_t t=a+1;t<b;++t) {
                if(sorted[t]==sorted[t-1]) continue;
                double gain=whole-error(a,t)-error(t,b);
                if(gain>best) {best=gain;group=g;split=t;}
            }
        }
        if(best<0) return false;
        for(size_t g=groups+1;g>group+1;--g) bounds[g]=bounds[g-1];
        bounds[group+1]=split; ++groups;
    }
    for(size_t j=0;j<k;++j)
        m.mean[j]=sorted.front()+(ps[bounds[j+1]]-ps[bounds[j]])/static_cast<double>(bounds[j+1]-bounds[j]);
    for(int iteration=0;iteration<50;++iteration) {
        double sums[4]={}, count[4]={};
        for(double v:x) {
            size_t b=0; for(size_t j=1;j<k;++j) if(std::abs(v-m.mean[j])<std::abs(v-m.mean[b])) b=j;
            sums[b]+=v-m.mean[b]; count[b]+=1;
        }
        bool changed=false;
        for(size_t j=0;j<k;++j) {
            if(count[j]==0) return false;
            double delta=sums[j]/count[j]; changed |= std::abs(delta)>1e-8*std::sqrt(floor_var)/0.001; m.mean[j]+=delta;
        }
        if(!changed) break;
    }
    double sums[4]={}, count[4]={};
    for(double v:x) {
        size_t b=0; for(size_t j=1;j<k;++j) if(std::abs(v-m.mean[j])<std::abs(v-m.mean[b])) b=j;
        sums[b]+=(v-m.mean[b])*(v-m.mean[b]); count[b]+=1;
    }
    for(size_t j=0;j<k;++j) {
        m.variance[j]=std::max(floor_var,sums[j]/count[j]); m.initial[j]=1.0/k;
        for(size_t l=0;l<k;++l) m.transition[j][l]= k==1 ? 1.0 : (j==l ? 0.98 : 0.02/(k-1));
    }
    }
    const double neg=-std::numeric_limits<double>::infinity();
    std::vector<double> alpha(n*k), scales(n), beta(k), prev(k);
    double last=neg;
    for(int it=0;it<=100;++it) {
        likelihood=0;
        for(size_t t=0;t<n;++t) {
            double norm=neg;
            for(size_t j=0;j<k;++j) {
                double p=t==0?log_prob(m.initial[j]):neg;
                if(t) for(size_t i=0;i<k;++i) p=log_add(p,alpha[(t-1)*k+i]+log_prob(m.transition[i][j]));
                alpha[t*k+j]=p+log_emit(x[t],m.mean[j],m.variance[j]);
                norm=log_add(norm,alpha[t*k+j]);
            }
            if(!std::isfinite(norm)) return false;
            scales[t]=norm; likelihood+=norm;
            for(size_t j=0;j<k;++j) alpha[t*k+j]-=norm;
        }
        bool finished=it==100 || (it && std::abs(likelihood-last)<1e-5);
        last=likelihood;
        double occ[4]={}, dx[4]={}, dx2[4]={}, trans[4][4]={}, initial[4]={};
        std::fill(beta.begin(),beta.end(),0.0);
        for(size_t t=n;t-- > 0;) {
            double norm=neg; for(size_t j=0;j<k;++j) norm=log_add(norm,alpha[t*k+j]+beta[j]);
            if(!std::isfinite(norm)) return false;
            for(size_t j=0;j<k;++j) {
                double g=std::exp(alpha[t*k+j]+beta[j]-norm), d=x[t]-m.mean[j];
                occ[j]+=g; dx[j]+=g*d; dx2[j]+=g*d*d;
                if(t==0) initial[j]=g;
            }
            if(t) {
                for(size_t i=0;i<k;++i) {
                    prev[i]=neg;
                    for(size_t j=0;j<k;++j) {
                        double q=log_prob(m.transition[i][j])+log_emit(x[t],m.mean[j],m.variance[j])+beta[j]-scales[t];
                        prev[i]=log_add(prev[i],q);
                        trans[i][j]+=std::exp(alpha[(t-1)*k+i]+q);
                    }
                }
                beta.swap(prev);
            }
        }
        if(finished) {
            for(size_t i=0;i<k;++i) posterior_weights[i]=occ[i];
            break;
        }
        for(size_t i=0;i<k;++i) {
            if(occ[i]<tiny) return false;
            double shift=dx[i]/occ[i];
            m.initial[i]=initial[i]; m.mean[i]+=shift;
            m.variance[i]=std::max(floor_var,dx2[i]/occ[i]-shift*shift);
            double sum=0; for(size_t j=0;j<k;++j) sum+=trans[i][j];
            if(sum<=tiny) return false;
            for(size_t j=0;j<k;++j) m.transition[i][j]=trans[i][j]/sum;
        }
    }
    return std::isfinite(likelihood);
}
}

extern "C" int sift_fit(const double *samples, size_t n, int requested, sift_model *out, sift_fit_info *info) {
    if(!out || !info || !valid(samples,n) || (requested!=0 && (requested<2 || requested>4))) return SIFT_INVALID;
    try {
        std::vector<double> sorted(samples,samples+n);
        std::sort(sorted.begin(),sorted.end());
        auto percentile = [&](double p) {
            double pos=p*static_cast<double>(n-1);
            size_t lo=static_cast<size_t>(pos), hi=std::min(lo+1,n-1);
            return sorted[lo]+(sorted[hi]-sorted[lo])*(pos-lo);
        };
        double span=percentile(0.995)-percentile(0.005);
        double floor_var=(span*0.001)*(span*0.001);
        if(!(span>0) || !std::isfinite(floor_var) || floor_var<=0) return SIFT_NUMERIC;
        size_t count=std::min<size_t>(n,200000); std::vector<double> x(count);
        size_t q=(n-1)/(count-1), r=(n-1)%(count-1);
        for(size_t i=0;i<count;++i) x[i]=samples[i*q+(i*r)/(count-1)];
        double best=std::numeric_limits<double>::infinity(); sift_model chosen{}, forced{};
        bool forced_ok=false; double weights[4]={}, forced_weights[4]={}, forced_score=0;
        for(int k=2;k<=4;++k) {
            sift_model m{}; double ll=0, candidate_weights[4]={};
            if(!train(x,static_cast<size_t>(k),floor_var,m,ll,candidate_weights)) continue;
            double score=-2*ll+(k*k+2*k-1)*std::log(static_cast<double>(count));
            if(k==requested) {forced=m; forced_ok=true; forced_score=score; std::copy(candidate_weights,candidate_weights+4,forced_weights);}
            if(score<best) { best=score; chosen=m; std::copy(candidate_weights,candidate_weights+4,weights); }
        }
        if(!std::isfinite(best) || (requested && !forced_ok)) return SIFT_NUMERIC;
        size_t bic_states=chosen.states;
        if(requested) {chosen=forced; best=forced_score; std::copy(forced_weights,forced_weights+4,weights);}
        auto close = [&]() {
            for(size_t i=0;i<chosen.states;++i)
                for(size_t j=i+1;j<chosen.states;++j)
                    if(std::abs(chosen.mean[i]-chosen.mean[j])<0.1*span) return true;
            return false;
        };
        int forced_close=requested!=0 && close();
        while(!requested && chosen.states>1 && close()) {
            const size_t k=chosen.states;
            size_t a=0,b=1; double distance=std::abs(chosen.mean[0]-chosen.mean[1]);
            for(size_t i=0;i<k;++i) for(size_t j=i+1;j<k;++j) {
                double d=std::abs(chosen.mean[i]-chosen.mean[j]);
                if(d<distance) {distance=d;a=i;b=j;}
            }
            const double *weight=weights;
            size_t map[4], next=0;
            for(size_t i=0;i<k;++i) if(i!=b) map[i]=next++;
            map[b]=map[a];
            double w[4]={}; sift_model smaller{}; smaller.states=k-1;
            for(size_t i=0;i<k;++i) {
                size_t u=map[i]; w[u]+=weight[i]; smaller.initial[u]+=chosen.initial[i];
                smaller.mean[u]+=weight[i]*(chosen.mean[i]-chosen.mean[a]);
                for(size_t j=0;j<k;++j) smaller.transition[u][map[j]]+=weight[i]*chosen.transition[i][j];
            }
            for(size_t u=0;u<k-1;++u) {
                if(w[u]<=0) return SIFT_NUMERIC;
                smaller.mean[u]=chosen.mean[a]+smaller.mean[u]/w[u];
                for(size_t v=0;v<k-1;++v) smaller.transition[u][v]/=w[u];
            }
            for(size_t i=0;i<k;++i) {
                size_t u=map[i]; double d=chosen.mean[i]-smaller.mean[u];
                smaller.variance[u]+=weight[i]*(chosen.variance[i]+d*d)/w[u];
            }
            double ll=0;
            if(!train(x,k-1,floor_var,smaller,ll,weights)) return SIFT_NUMERIC;
            chosen=smaller;
        }
        *out=chosen; *info={best,span,bic_states,chosen.states,forced_close}; return chosen.states==1 ? SIFT_ONE_STATE : SIFT_OK;
    } catch(...) { return SIFT_NUMERIC; }
}

extern "C" int sift_decode(const sift_model *m, const double *x, size_t n, unsigned char *states, size_t capacity) {
    sift_filter check{};
    if(!m || !states || !x || !n || capacity<n || sift_filter_init(&check,m)!=SIFT_OK) return SIFT_INVALID;
    for(size_t t=0;t<n;++t) if(!std::isfinite(x[t])) return SIFT_INVALID;
    try {
        size_t k=m->states;
        if(n>std::numeric_limits<size_t>::max()/k) return SIFT_INVALID;
        std::vector<unsigned char> back(n*k); double prev[4], next[4];
        auto emission = [&](size_t t, size_t j) {
            double z=(x[t]-m->mean[j])/std::sqrt(m->variance[j]);
            return -0.5*(std::log(6.2831853071795864769)+std::log(m->variance[j])+z*z);
        };
        auto log_probability = [](double p) { return p>0 ? std::log(p) : -std::numeric_limits<double>::infinity(); };
        for(size_t j=0;j<k;++j) prev[j]=log_probability(m->initial[j])+emission(0,j);
        for(size_t t=1;t<n;++t) {
            for(size_t j=0;j<k;++j) {
                size_t best=0; double score=prev[0]+log_probability(m->transition[0][j]);
                for(size_t i=1;i<k;++i) { double q=prev[i]+log_probability(m->transition[i][j]); if(q>score) {score=q;best=i;} }
                next[j]=score+emission(t,j); back[t*k+j]=static_cast<unsigned char>(best);
            }
            for(size_t j=0;j<k;++j) prev[j]=next[j];
        }
        size_t best=0; for(size_t j=1;j<k;++j) if(prev[j]>prev[best]) best=j;
        if(!std::isfinite(prev[best])) return SIFT_NUMERIC;
        for(size_t t=n;t-- >0;) {states[t]=static_cast<unsigned char>(best); if(t) best=back[t*k+best];}
        return SIFT_OK;
    } catch(...) { return SIFT_NUMERIC; }
}

extern "C" int sift_merge_dwell(unsigned char *s, size_t n, size_t minimum) {
    if(!s || !n || !minimum) return SIFT_INVALID;
    for(size_t i=0;i<n;++i) if(s[i]>=SIFT_MAX_STATES) return SIFT_INVALID;
    size_t start=0;
    while(start<n) {
        size_t end=start+1; while(end<n && s[end]==s[start]) ++end;
        if(end-start<minimum && (start>0 || end<n)) {
            unsigned char replacement=start>0?s[start-1]:s[end];
            std::fill(s+start,s+end,replacement);
            start=start==0 ? 0 : end;
        } else start=end;
    }
    return SIFT_OK;
}

extern "C" int sift_cycle(const double *x, size_t n, double step, size_t max_lag, double *seconds) {
    if(!seconds || !valid(x,n) || !std::isfinite(step) || step<=0 || max_lag<2) return SIFT_INVALID;
    try {
        double mean=0, slope=0, mid=(n-1)*0.5, denom=0;
        for(size_t i=0;i<n;++i) {mean+=x[i]/n; denom+=(static_cast<double>(i)-mid)*(static_cast<double>(i)-mid);}
        for(size_t i=0;i<n;++i) slope+=(static_cast<double>(i)-mid)*(x[i]-mean)/denom;
        std::vector<double> y(n); double energy=0;
        for(size_t i=0;i<n;++i) {y[i]=x[i]-mean-slope*(static_cast<double>(i)-mid); energy+=y[i]*y[i];}
        if(!(energy>0) || !std::isfinite(energy)) return SIFT_NUMERIC;
        max_lag=std::min(max_lag,n-1);
        std::vector<double> ac(max_lag+1);
        for(size_t lag=0;lag<=max_lag;++lag) {for(size_t i=0;i<n-lag;++i) ac[lag]+=y[i]*y[i+lag]; ac[lag]/=energy;}
        for(size_t lag=1;lag<max_lag;++lag) if(ac[lag]>0.3 && ac[lag]>ac[lag-1] && ac[lag]>=ac[lag+1]) {
            double d=ac[lag-1]-2*ac[lag]+ac[lag+1];
            double offset=d!=0?0.5*(ac[lag-1]-ac[lag+1])/d:0;
            *seconds=(lag+offset)*step; return SIFT_OK;
        }
        return SIFT_NUMERIC;
    } catch(...) {return SIFT_NUMERIC;}
}
