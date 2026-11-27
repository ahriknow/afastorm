use afastorm::Model;

#[derive(Model)]
#[orm(index(owner_id, missing))]
struct IndexedModel {
    owner_id: String,
}

fn main() {}
