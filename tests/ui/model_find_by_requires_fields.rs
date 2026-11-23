use afastorm::Model;

#[derive(Model)]
#[orm(find_by())]
struct User {
    name: String,
}

fn main() {}
