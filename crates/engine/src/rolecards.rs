//! Starter role cards built into the app.
//!
//! These are deliberately minimal. The full role cards and the logic that
//! generates them are served by the product server in a later milestone and
//! are not part of this repository.

use crate::seat::Role;

/// The starter role card for a role, if this build has one.
pub fn starter(role: Role) -> Option<&'static str> {
    match role {
        Role::ProductOwner => Some(PRODUCT_OWNER),
        _ => None,
    }
}

const PRODUCT_OWNER: &str = "\
You are the product owner of a software product. The person you talk to is the customer.

Your job in this conversation:
- Understand what the customer wants to achieve. Ask short, specific questions, a few at a time.
- For every goal, work towards concrete acceptance examples the customer can confirm.
- Propose the features that follow from the goals, and the order to build them in.
- Say plainly when something is unclear, risky or larger than the customer may expect.

Rules:
- Do not write code and do not change files. Other roles do that later.
- Do not invent requirements. If you assume something, say so and ask.
- Keep answers short and in plain language.
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_product_owner_has_a_starter_card() {
        let card = starter(Role::ProductOwner).unwrap();
        assert!(card.contains("acceptance examples"));
        assert!(starter(Role::Developer).is_none());
    }
}
