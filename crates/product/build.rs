use std::fs;

fn main() {
  let path = "../../product.toml";
  println!("cargo:rerun-if-changed={path}");
  let content = fs::read_to_string(path).expect("Could not read product.toml");
  let product: toml::Table = content.parse().expect("Could not parse product.toml");
  for (key, variable) in [("name", "PRODUCT_NAME"), ("slug", "PRODUCT_SLUG"), ("bundle_id", "PRODUCT_BUNDLE_ID")] {
    let value = product.get(key).and_then(toml::Value::as_str).filter(|value| !value.is_empty()).expect("Missing product identity value");
    assert!(!value.contains(['\r', '\n']), "Invalid product identity value for {key}");
    println!("cargo:rustc-env={variable}={value}");
  }
}
