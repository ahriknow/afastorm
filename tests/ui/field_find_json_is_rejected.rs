use afastorm::Model;

#[derive(Model)]
struct User {
    #[orm(find_json)]
    profile: serde_json::Value,
}

fn main() {}
