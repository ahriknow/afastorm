use afastorm::Model;

#[derive(Model)]
struct User {
    #[orm(auto_increment)]
    id: i64,
}

fn main() {}
