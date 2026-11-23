use afastorm::Model;

#[derive(Model)]
struct User {
    #[orm(find_by(name))]
    name: String,
}

fn main() {}
