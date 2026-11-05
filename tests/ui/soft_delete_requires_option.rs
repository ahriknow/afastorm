use afastorm::Model;

#[derive(Model)]
struct InvalidSoftDelete {
    #[orm(soft_delete)]
    deleted_at: String,
}

fn main() {}
