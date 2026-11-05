use afastorm::Model;

#[derive(Model)]
#[orm(find_json(name.path, eq))]
struct User {
    name: String,
}

fn main() {}
