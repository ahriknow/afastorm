use afastorm::Model;

#[derive(Model)]
struct User {
    #[orm(ignore, primary_key)]
    local_id: i64,
}

fn main() {}
