//! Mutations GitHub déclenchées depuis l'interface.

use crate::github::Api;
use crate::model::{Action, Pr};
use anyhow::{Result, bail};
use serde_json::json;

const MERGE: &str = r#"
mutation($id: ID!, $method: PullRequestMergeMethod!, $oid: GitObjectID) {
  mergePullRequest(input: { pullRequestId: $id, mergeMethod: $method, expectedHeadOid: $oid }) { pullRequest { merged } }
}"#;
const DELETE_REF: &str = r#"
mutation($ref: ID!) { deleteRef(input: { refId: $ref }) { clientMutationId } }"#;
const ENABLE_AUTO_MERGE: &str = r#"
mutation($id: ID!, $method: PullRequestMergeMethod!) {
  enablePullRequestAutoMerge(input: { pullRequestId: $id, mergeMethod: $method }) { clientMutationId }
}"#;
const DISABLE_AUTO_MERGE: &str = r#"
mutation($id: ID!) { disablePullRequestAutoMerge(input: { pullRequestId: $id }) { clientMutationId } }"#;
const APPROVE: &str = r#"
mutation($id: ID!, $body: String) {
  addPullRequestReview(input: { pullRequestId: $id, event: APPROVE, body: $body }) { clientMutationId }
}"#;
const READY: &str = r#"
mutation($id: ID!) { markPullRequestReadyForReview(input: { pullRequestId: $id }) { clientMutationId } }"#;
const TO_DRAFT: &str = r#"
mutation($id: ID!) { convertPullRequestToDraft(input: { pullRequestId: $id }) { clientMutationId } }"#;
const UPDATE_BRANCH: &str = r#"
mutation($id: ID!, $oid: GitObjectID) {
  updatePullRequestBranch(input: { pullRequestId: $id, expectedHeadOid: $oid }) { clientMutationId }
}"#;
const CLOSE: &str = r#"
mutation($id: ID!) { closePullRequest(input: { pullRequestId: $id }) { clientMutationId } }"#;

impl Api {
    /// Exécute une action. Renvoie un avertissement si l'action principale a réussi
    /// mais pas une étape secondaire (ex. suppression de branche).
    pub async fn run(&self, pr: &Pr, action: &Action) -> Result<Option<String>> {
        if self.is_demo() {
            tokio::time::sleep(std::time::Duration::from_millis(700)).await;
            return Ok(None);
        }
        let id = &pr.id;
        match action {
            Action::Merge { method, delete_branch } => {
                let data = self
                    .graphql(MERGE, json!({ "id": id, "method": method.api(), "oid": pr.caps.head_oid }))
                    .await?;
                if data["mergePullRequest"]["pullRequest"]["merged"].as_bool() != Some(true) {
                    bail!("GitHub n’a pas confirmé le merge");
                }
                if *delete_branch
                    && let Some(ref_id) = &pr.caps.head_ref_id
                    && let Err(e) = self.graphql(DELETE_REF, json!({ "ref": ref_id })).await
                {
                    return Ok(Some(format!("Branche non supprimée : {e}")));
                }
            }
            Action::EnableAutoMerge { method } => {
                self.graphql(ENABLE_AUTO_MERGE, json!({ "id": id, "method": method.api() })).await?;
            }
            Action::DisableAutoMerge => {
                self.graphql(DISABLE_AUTO_MERGE, json!({ "id": id })).await?;
            }
            Action::Approve { comment } => {
                let body = (!comment.trim().is_empty()).then(|| comment.trim().to_string());
                self.graphql(APPROVE, json!({ "id": id, "body": body })).await?;
            }
            Action::ReadyForReview => {
                self.graphql(READY, json!({ "id": id })).await?;
            }
            Action::ConvertToDraft => {
                self.graphql(TO_DRAFT, json!({ "id": id })).await?;
            }
            Action::UpdateBranch => {
                self.graphql(UPDATE_BRANCH, json!({ "id": id, "oid": pr.caps.head_oid })).await?;
            }
            Action::Close => {
                self.graphql(CLOSE, json!({ "id": id })).await?;
            }
        }
        Ok(None)
    }
}
