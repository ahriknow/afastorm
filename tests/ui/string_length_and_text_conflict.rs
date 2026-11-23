use afastorm::Model;

#[derive(Model)]
struct Article {
    #[orm(length = 1000, text)]
    body: String,
}

fn main() {}
