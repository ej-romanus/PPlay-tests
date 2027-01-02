//! Add-ons: looking them up, adding them, and being rid of them.

mod add_addon_sheet;
mod addon_check;
mod addon_page;
mod addons_page;
mod shop_page;

pub use add_addon_sheet::{AddAddon, AddonAct, AddonAnswer, AddonButton, AddonLook};
pub use addon_check::AddonCheck;
pub use addon_page::AddonPage;
pub use addons_page::{AddonsButton, AddonsPage};
pub use shop_page::{ShopContent, ShopPage};

use crate::core::{Core, CoreCommand, Url};

/// As the core wrote its address, which is how it finds it again.
fn remove(core: &Core, address: &str) { if let Ok(url) = Url::parse(address) { core.send(CoreCommand::RemoveAddon { url }) } }

#[cfg(test)]
mod tests;
