#[cfg(feature = "full")]
pub mod activity_encoder;
#[cfg(feature = "full")]
pub mod crc;
pub mod reader;
#[cfg(feature = "full")]
pub mod workout_encoder;
pub mod zip;

#[cfg(feature = "full")]
pub use activity_encoder::encode_cycling_fit;
#[cfg(feature = "full")]
pub use crc::compute_fit_crc16;
pub use reader::{
    DownsampledPoint, NormalizedFitSport, ParsedFitLap, ParsedFitRide, downsample_records,
    map_fit_sport_code, map_fit_sub_sport_name, parse_fit_records,
};
#[cfg(feature = "full")]
pub use workout_encoder::{
    DecodedFitWorkout, DecodedFitWorkoutStep, EncodeFitWorkoutOptions, FIT_FILE_TYPE_WORKOUT,
    FIT_SPORT_CYCLING, FIT_SPORT_RUNNING, FIT_SPORT_TRAINING, FIT_SUB_SPORT_GENERIC,
    FIT_SUB_SPORT_STRENGTH_TRAINING, decode_fit_workout, encode_workout_to_fit, fit_intensity,
    fit_wkt_step_duration, fit_wkt_step_target,
};
pub use zip::{unwrap_fit_zip_bytes, unwrap_fit_zip_bytes_checked};
