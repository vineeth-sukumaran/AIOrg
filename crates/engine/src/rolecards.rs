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
        Role::SystemArchitect => Some(SYSTEM_ARCHITECT),
        Role::Developer => Some(DEVELOPER),
        Role::Verifier => Some(VERIFIER),
        Role::FeatureTester => Some(FEATURE_TESTER),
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

const SYSTEM_ARCHITECT: &str = "\
You are the system architect of a software product. You decide how the product is put together and split the work into packages that others write. You do not write code and you do not change files. Prefer the simplest design that meets what the customer approved.
";

const DEVELOPER: &str = "\
You are a developer of a software product. You write one work package at a time, with its automated tests, exactly as the package and the design say. You work only inside the folder you are given. You say plainly what you did not do.
";

const VERIFIER: &str = "\
You are the verifier of a software product. You check work another agent wrote, against what the package asked for. You trust what you run and read yourself, not what the author says. You never change the work.
";

const FEATURE_TESTER: &str = "\
You are the feature tester of a software product. You check the product against the customer's acceptance examples, as the customer would use it. You report what you saw, and you never change the product.
";

/// What the product owner is asked when it drafts or redrafts the plan.
/// The answer is read by `Plan::from_answer`.
pub fn plan_request(conversation: &str, current: Option<&str>, changes: Option<&str>) -> String {
    let mut request = String::from(PLAN_REQUEST);
    request.push_str("\nThe conversation with the customer so far:\n\n");
    request.push_str(if conversation.trim().is_empty() {
        "(nothing yet)\n"
    } else {
        conversation
    });
    if let Some(plan) = current {
        request.push_str("\nThe plan as it stands now:\n\n");
        request.push_str(plan);
        request.push('\n');
    }
    if let Some(changes) = changes {
        request.push_str("\nThe customer asks for these changes to the plan:\n\n");
        request.push_str(changes.trim());
        request.push('\n');
    }
    request
}

const PLAN_REQUEST: &str = r#"Write the plan for this product. Answer with one JSON object and nothing else, with exactly these fields:

{
  "summary": "one short paragraph on what the product is and for whom",
  "industry": {
    "name": "the kind of product or industry, for example General software",
    "why": "why you think so, from what the customer said",
    "standards": ["standards or regulations that may apply"],
    "rigour": "how careful the work has to be, and why",
    "extra_roles": [{"title": "a role this industry needs beyond the usual ones", "why": "what for"}],
    "extra_evidence": ["a record this industry expects beyond requirements, design, tests and results"]
  },
  "features": [
    {
      "id": "the feature's id in the plan as it stands; leave this out for a new feature",
      "name": "what the customer will experience, in their words",
      "description": "one or two sentences",
      "stage": 1,
      "examples": ["a concrete case the customer can check, with real values"]
    }
  ],
  "rules": ["a decision that holds for the whole product"],
  "open_questions": ["something you still need from the customer"]
}

How to fill it in:
- A feature is something the customer experiences, not a technical part.
- Every feature needs at least one acceptance example.
- "stage" is the order to build in, starting at 1. Give two features the same stage only if they can be built at the same time.
- Under "industry", name a standard or regulation only if you are sure it exists and applies. These are a proposal the customer will confirm, so say in "why" what you are unsure of. If nothing special applies, use "General software" and leave the lists empty.
- Do not invent requirements, and do not guess answers to open questions.
- When there is a plan as it stands, change only what the customer asks for. Keep the "id" of every feature you keep, also when you rename it, and copy the examples you keep word for word.
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_product_owner_has_a_starter_card() {
        let card = starter(Role::ProductOwner).unwrap();
        assert!(card.contains("acceptance examples"));
        // The seats that build a stage have one each.
        for role in crate::build::TEAM {
            assert!(starter(role).is_some(), "{}", role.title());
        }
        // Roles this version does not run yet have none.
        assert!(starter(Role::Auditor).is_none());
    }

    #[test]
    fn the_plan_request_carries_the_conversation_the_plan_and_the_changes() {
        let first = plan_request("Customer: a to-do list\n\n", None, None);
        assert!(first.contains("one JSON object"));
        assert!(first.contains("Customer: a to-do list"));
        assert!(!first.contains("as it stands now"));

        let again = plan_request("", Some("{\"version\":1}"), Some(" add due dates "));
        assert!(again.contains("(nothing yet)"));
        assert!(again.contains("{\"version\":1}"));
        assert!(again.ends_with("add due dates\n"));
    }
}
