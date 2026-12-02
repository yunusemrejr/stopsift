#ifndef STOPSIFT_CORE_H
#define STOPSIFT_CORE_H

#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

enum { SIFT_OK = 0, SIFT_INVALID = 1, SIFT_NUMERIC = 2, SIFT_ONE_STATE = 3 };
enum { SIFT_MAX_STATES = 4 };

typedef struct {
    size_t states;
    double initial[SIFT_MAX_STATES];
    double transition[SIFT_MAX_STATES][SIFT_MAX_STATES];
    double mean[SIFT_MAX_STATES];
    double variance[SIFT_MAX_STATES];
} sift_model;

typedef struct {
    sift_model model;
    double probability[SIFT_MAX_STATES];
    int started;
} sift_filter;

int sift_filter_init(sift_filter *filter, const sift_model *model);
int sift_filter_push(sift_filter *filter, double sample, size_t *state, double *probability);

#ifdef __cplusplus
}
#endif
#endif
