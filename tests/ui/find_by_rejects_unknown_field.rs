use afastorm::Model;

#[derive(Model)]
#[orm(find_by(email, missing))]
struct User {
    email: String,
}

fn main() {}
