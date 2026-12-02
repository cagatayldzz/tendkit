//! Product identity embedded from the workspace's product.toml.

pub const NAME: &str = env!("PRODUCT_NAME");
pub const SLUG: &str = env!("PRODUCT_SLUG");
pub const BUNDLE_ID: &str = env!("PRODUCT_BUNDLE_ID");
pub const APP_BUNDLE: &str = concat!(env!("PRODUCT_NAME"), ".app");
