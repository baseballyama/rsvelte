use super::{INLINE, UniqueNames};
use crate::parse::attribute::Unique;

#[test]
fn a_name_given_twice_is_found_before_and_after_the_names_move_to_the_hash_set() {
    let names: Vec<String> = (0..INLINE * 2).map(|i| format!("a{i}")).collect();
    let mut unique = UniqueNames::default();
    for (count, name) in names.iter().enumerate() {
        assert!(!unique.contains((Unique::Attribute, name)), "{name}");
        unique.insert((Unique::Attribute, name));
        for given in &names[..=count] {
            assert!(
                unique.contains((Unique::Attribute, given)),
                "{given} after {count}"
            );
        }
        assert!(!unique.contains((Unique::Class, name)), "another namespace");
    }
    unique.clear();
    assert!(!unique.contains((Unique::Attribute, &names[0])));
    assert!(!unique.contains((Unique::Attribute, &names[INLINE + 1])));
}
