use afastorm::Model;

#[derive(Model)]
#[orm(find_json(missing.path, eq))]
struct User {
    profile: serde_json::Value,
}

fn main() {}
