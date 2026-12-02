#[repr(C)]
#[derive(Clone, Default)]
pub struct Model {
    pub states: usize,
    pub initial: [f64; 4],
    pub transition: [[f64; 4]; 4],
    pub mean: [f64; 4],
    pub variance: [f64; 4],
}
#[repr(C)]
#[derive(Default)]
pub struct FitInfo {
    pub bic: f64,
    pub span: f64,
    pub bic_states: usize,
    pub final_states: usize,
    pub forced_states_close: i32,
}
extern "C" {
    fn sift_fit(
        samples: *const f64,
        n: usize,
        states: i32,
        model: *mut Model,
        info: *mut FitInfo,
    ) -> i32;
    fn sift_decode(
        model: *const Model,
        samples: *const f64,
        n: usize,
        states: *mut u8,
        capacity: usize,
    ) -> i32;
    fn sift_merge_dwell(states: *mut u8, n: usize, min_samples: usize) -> i32;
    fn sift_cycle(
        samples: *const f64,
        n: usize,
        step: f64,
        max_lag: usize,
        seconds: *mut f64,
    ) -> i32;
}
pub fn fit(samples: &[f64], states: i32) -> Result<(Model, FitInfo), String> {
    if samples.len() < 2 || samples.iter().any(|x| !x.is_finite()) {
        return Err("Expected at least two finite samples.".into());
    }
    let mut model = Model::default();
    let mut info = FitInfo::default();
    let status = unsafe {
        sift_fit(
            samples.as_ptr(),
            samples.len(),
            states,
            &mut model,
            &mut info,
        )
    };
    match status {
        0 => Ok((model, info)),
        3 => Err("One state only: nothing to separate.".into()),
        _ => Err(
            "Could not fit states; the signal may be flat or contain too few distinct levels."
                .into(),
        ),
    }
}
pub fn decode(model: &Model, samples: &[f64], min_samples: usize) -> Result<Vec<u8>, String> {
    if samples.is_empty() || min_samples == 0 || samples.iter().any(|x| !x.is_finite()) {
        return Err("Expected a nonempty finite segment and a positive dwell.".into());
    }
    let mut result = vec![0; samples.len()];
    let status = unsafe {
        sift_decode(
            model,
            samples.as_ptr(),
            samples.len(),
            result.as_mut_ptr(),
            result.len(),
        )
    };
    if status != 0 {
        return Err("Could not decode the signal segment.".into());
    }
    let status = unsafe { sift_merge_dwell(result.as_mut_ptr(), result.len(), min_samples) };
    if status != 0 {
        return Err("Could not merge short state runs.".into());
    }
    Ok(result)
}
pub fn cycle(samples: &[f64], step: f64) -> Option<f64> {
    if samples.len() < 4
        || !step.is_finite()
        || step <= 0.0
        || samples.iter().any(|x| !x.is_finite())
    {
        return None;
    }
    let mut seconds = 0.0;
    let lag = (samples.len() / 2)
        .min((600.0 / step).ceil() as usize)
        .max(2);
    let status = unsafe { sift_cycle(samples.as_ptr(), samples.len(), step, lag, &mut seconds) };
    (status == 0).then_some(seconds)
}
