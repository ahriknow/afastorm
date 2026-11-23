use afastorm::Model;

#[derive(Model)]
#[orm(find_json)]
struct User {
    profile: serde_json::Value,
}

fn main() {}
