use afastorm::Model;

#[derive(Model)]
struct User {
    #[orm(text)]
    id: i64,
}

fn main() {}
