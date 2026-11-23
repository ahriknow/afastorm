use afastorm::Model;

#[derive(Model)]
struct User {
    #[orm(length = 255)]
    id: i64,
}

fn main() {}
