//! A newer version that is ready, on Home.

use crate::prelude::*;

/// Stands in until the app can update itself.
pub struct UpdateCard;

impl View for UpdateCard { fn body(&self, _: &mut Cx) -> El { empty() } }
