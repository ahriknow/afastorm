use afastorm::Model;

#[derive(Model)]
struct IndexedModel {
    #[orm(index(email))]
    email: String,
}

fn main() {}
