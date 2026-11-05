use afastorm::Model;

#[derive(Model)]
struct User {
    name: String,
}

fn main() {
    let _ = User::name.gte(12_i64);
}
