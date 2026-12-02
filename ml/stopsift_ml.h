#ifndef STOPSIFT_ML_H
#define STOPSIFT_ML_H
#include "../core/stopsift_core.h"
#ifdef __cplusplus
extern "C" {
#endif
typedef struct {
    double bic;
    double span;
    size_t bic_states;
    size_t final_states;
    int forced_states_close;
} sift_fit_info;
/* Samples must already be filtered and must not contain gaps. */
/* requested_states is 0 for BIC selection, or 2 to 4.
   SIFT_ONE_STATE means the returned model has one state and nothing to separate. */
int sift_fit(const double *samples, size_t n, int requested_states, sift_model *model, sift_fit_info *info);
/* Decode n >= 1 finite samples into at least n caller-owned bytes. */
int sift_decode(const sift_model *model, const double *samples, size_t n, unsigned char *states, size_t capacity);
int sift_merge_dwell(unsigned char *states, size_t n, size_t min_samples);
int sift_cycle(const double *samples, size_t n, double step, size_t max_lag, double *seconds);
#ifdef __cplusplus
}
#endif
#endif
