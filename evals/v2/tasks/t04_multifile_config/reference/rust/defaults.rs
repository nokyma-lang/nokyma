use std::collections::BTreeMap;

pub fn default_config() -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    m.insert("host".to_string(), "127.0.0.1".to_string());
    m.insert("port".to_string(), "8080".to_string());
    m.insert("stage".to_string(), "prod".to_string());
    m
}
