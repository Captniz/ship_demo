//! This module contains utils to generate seeds and tokens.

use logging::{Fields, LogContext, Source, error, trace};
use rand::{TryRng, rngs::SysRng};
use shared::{Round, Seed, ShipId, TurnToken};

/// Seeder is a utility struct that provides methods to generate seeds and tokens for the game.
pub struct Seeder;

impl Seeder {
    /// Generates a random seed for the archipelago.
    pub fn generate_archipelago_seed() -> Seed {
        let log_ctx = LogContext::new(Source::Chart);
        let log_fields = Fields::default();
        let generated_seed = match SysRng.try_next_u64() {
            Ok(seed) => seed,
            Err(err) => {
                error(
                    log_ctx,
                    log_fields,
                    format!("Unable to generate archipelago seed due to error :\n{}", err),
                );
                panic!("Unable to generate archipelago seed due to error :\n{}", err);
            }
        };

        trace(
            log_ctx,
            log_fields,
            format!("Generated archipelago seed : {}", generated_seed),
        );
        return generated_seed;
    }

    /// Generates a random seed for the weather.
    pub fn generate_weather_seed() -> Seed {
        let log_ctx = LogContext::new(Source::Chart);
        let log_fields = Fields::default();
        let generated_seed = match SysRng.try_next_u64() {
            Ok(seed) => seed,
            Err(err) => {
                error(
                    log_ctx,
                    log_fields,
                    format!("Unable to generate weather seed due to error :\n{}", err),
                );

                panic!("Unable to generate weather seed due to error :\n{}", err);
            }
        };

        trace(
            log_ctx,
            log_fields,
            format!("Generated weather seed : {}", generated_seed),
        );
        return generated_seed;
    }

    /// Generates a random turn token for a given ship and round.
    pub fn generate_turntoken(shipid: ShipId, round: Round) -> TurnToken {
        let log_ctx = LogContext {
            source: Source::Admiralty,
            round: Some(round),
            dir: None,
            ship: Some(shipid),
        };
        let log_fields = Fields::default();
        let generated_seed = match SysRng.try_next_u64() {
            Ok(seed) => seed,
            Err(err) => {
                error(
                    log_ctx,
                    log_fields,
                    format!("Unable to generate turntoken due to error :\n{}", err),
                );
                panic!("Unable to generate turntoken due to error :\n{}", err);
            }
        };

        trace(log_ctx, log_fields, format!("Generated turntoken : {}", generated_seed));
        return TurnToken::new(generated_seed);
    }
}
