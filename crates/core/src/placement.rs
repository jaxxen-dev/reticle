/* SPDX-License-Identifier: MIT
 * Copyright (C) 2026 Jaxxen
 */

//! The overlay's placement options, which `reticle` takes and `reticle-editor` passes on to the
//! overlay it starts.

use clap::{Args, ValueEnum};

use crate::raster::{Lean, Position};

#[derive(Args, Clone, PartialEq, Eq, Debug, Default)]
pub struct Placement {
    /// The output (monitor) to draw on, such as DP-1; defaults to the one the compositor picks
    #[arg(short, long, value_name = "NAME")]
    pub output: Option<String>,

    /// Move the crosshair right by this many physical pixels (negative moves it left)
    #[arg(
        long,
        value_name = "PIXELS",
        default_value_t = 0,
        allow_negative_numbers = true
    )]
    pub offset_x: i32,

    /// Move the crosshair down by this many physical pixels (negative moves it up)
    #[arg(
        long,
        value_name = "PIXELS",
        default_value_t = 0,
        allow_negative_numbers = true
    )]
    pub offset_y: i32,

    /// Where the crosshair goes when it cannot sit exactly on the screen's center: half a pixel
    /// down and right of it, or up and left
    #[arg(long, value_enum, value_name = "SIDE", default_value_t = Lean::DownRight)]
    pub center: Lean,
}

impl Placement {
    pub fn position(&self) -> Position {
        Position {
            lean: self.center,
            offset: (self.offset_x, self.offset_y),
        }
    }

    /// The `reticle` arguments for this placement, leaving out the defaults.
    pub fn args(&self) -> Vec<String> {
        let mut args = Vec::new();
        if let Some(output) = &self.output {
            args.push(format!("--output={output}"));
        }
        if self.offset_x != 0 {
            args.push(format!("--offset-x={}", self.offset_x));
        }
        if self.offset_y != 0 {
            args.push(format!("--offset-y={}", self.offset_y));
        }
        if self.center != Lean::default()
            && let Some(center) = self.center.to_possible_value()
        {
            args.push(format!("--center={}", center.get_name()));
        }
        args
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;

    #[derive(Parser)]
    struct Cli {
        #[command(flatten)]
        placement: Placement,
    }

    fn round_trip(placement: &Placement) -> Placement {
        let args = std::iter::once("reticle".to_owned()).chain(placement.args());
        Cli::try_parse_from(args).unwrap().placement
    }

    #[test]
    fn args_round_trip() {
        assert!(Placement::default().args().is_empty());
        for placement in [
            Placement::default(),
            Placement {
                output: Some("DP-1".into()),
                offset_x: -3,
                offset_y: 2,
                center: Lean::UpLeft,
            },
            Placement {
                output: Some("-odd name=".into()),
                offset_x: i32::MIN,
                ..Placement::default()
            },
        ] {
            assert_eq!(round_trip(&placement), placement);
        }
    }
}
