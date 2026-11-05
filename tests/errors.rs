use afastorm::Error;

#[test]
fn displays_core_orm_errors() {
    assert_eq!(
        Error::MissingPrimaryKey.to_string(),
        "model has no primary key"
    );
    assert_eq!(
        Error::ModelNotRegistered("User").to_string(),
        "model `User` is not registered"
    );
    assert_eq!(
        Error::InvalidIdentifier("bad-name".to_owned()).to_string(),
        "invalid SQL identifier: bad-name"
    );
}
