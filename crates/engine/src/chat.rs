//! The conversation between the customer and the product owner.

use serde::{Deserialize, Serialize};

use crate::ids;
use crate::tools::{ToolId, Usage};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Speaker {
    Customer,
    ProductOwner,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatTurn {
    pub speaker: Speaker,
    pub text: String,
    pub at: u64,
    /// Set on product owner turns: the tool that produced the answer and
    /// what the session used.
    pub tool: Option<ToolId>,
    pub usage: Option<Usage>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Chat {
    pub turns: Vec<ChatTurn>,
}

impl Chat {
    pub fn push_customer(&mut self, text: &str) {
        self.turns.push(ChatTurn {
            speaker: Speaker::Customer,
            text: text.to_string(),
            at: ids::now(),
            tool: None,
            usage: None,
        });
    }

    pub fn push_product_owner(&mut self, text: &str, tool: ToolId, usage: Usage) -> &ChatTurn {
        self.turns.push(ChatTurn {
            speaker: Speaker::ProductOwner,
            text: text.to_string(),
            at: ids::now(),
            tool: Some(tool),
            usage: Some(usage),
        });
        self.turns.last().expect("just pushed")
    }

    /// The recent conversation as text, one speaker per paragraph.
    pub fn transcript(&self, keep_turns: usize) -> String {
        let start = self.turns.len().saturating_sub(keep_turns);
        self.turns[start..]
            .iter()
            .map(|turn| {
                let who = match turn.speaker {
                    Speaker::Customer => "Customer",
                    Speaker::ProductOwner => "Product owner",
                };
                format!("{who}: {}\n\n", turn.text.trim())
            })
            .collect()
    }

    /// The prompt for the next product owner session: the recent
    /// conversation, then the customer's new message. Every session starts
    /// fresh, so the conversation so far has to travel with it.
    pub fn prompt_for(&self, message: &str, keep_turns: usize) -> String {
        let start = self.turns.len().saturating_sub(keep_turns);
        let mut prompt = String::new();
        if start < self.turns.len() {
            prompt.push_str("The conversation so far:\n\n");
            for turn in &self.turns[start..] {
                let who = match turn.speaker {
                    Speaker::Customer => "Customer",
                    Speaker::ProductOwner => "Product owner",
                };
                prompt.push_str(&format!("{who}: {}\n\n", turn.text.trim()));
            }
            prompt.push_str("The customer now says:\n\n");
        }
        prompt.push_str(message.trim());
        prompt
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_message_is_sent_as_it_is() {
        let chat = Chat::default();
        assert_eq!(
            chat.prompt_for("  Build a notes app  ", 20),
            "Build a notes app"
        );
    }

    #[test]
    fn later_messages_carry_the_recent_conversation() {
        let mut chat = Chat::default();
        chat.push_customer("Build a notes app");
        chat.push_product_owner("Who will use it?", ToolId::ClaudeCode, Usage::default());
        chat.push_customer("Just me");
        chat.push_product_owner("On which devices?", ToolId::ClaudeCode, Usage::default());

        let prompt = chat.prompt_for("Phone and laptop", 2);
        assert!(
            !prompt.contains("Build a notes app"),
            "older turns are dropped"
        );
        assert!(prompt.contains("Customer: Just me"));
        assert!(prompt.contains("Product owner: On which devices?"));
        assert!(prompt.ends_with("Phone and laptop"));
    }
}
