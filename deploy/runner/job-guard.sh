#!/usr/bin/env bash
# Pre-job hook for the self-hosted deploy runner (deploy/README.md, "Auto-Deploy").
#
# Install outside the runner directory, owned by root, and point the runner at it:
#   sudo install -o root -g root -m 0755 deploy/runner/job-guard.sh /usr/local/lib/blossom/runner-job-guard.sh
#   echo 'ACTIONS_RUNNER_HOOK_JOB_STARTED=/usr/local/lib/blossom/runner-job-guard.sh' >> ~/actions-runner/.env
#
# The runner calls this before any step of every job. A non-zero exit fails the job before
# anything from the workflow runs. Anyone with write access can push a branch with a workflow
# that says `runs-on: self-hosted`; this hook makes sure only the allowed workflows (deploy, APK release, Docker image) from the
# default branch, started by an allowed account (or by schedule), ever runs here.
#
# Optional overrides in ~/actions-runner/.env (restart the runner afterwards):
#   BLOSSOM_RUNNER_BRANCH=main
#   BLOSSOM_RUNNER_WORKFLOW=.github/workflows/deploy.yml,.github/workflows/release-apk.yml,.github/workflows/release-image.yml   (comma-separated)
#   BLOSSOM_RUNNER_ALLOWED_ACTORS=owner,other   (default: the repository owner)
set -euo pipefail

branch="${BLOSSOM_RUNNER_BRANCH:-main}"
workflows="${BLOSSOM_RUNNER_WORKFLOW:-.github/workflows/deploy.yml,.github/workflows/release-apk.yml,.github/workflows/release-image.yml}"
repo="${GITHUB_REPOSITORY:-}"
allowed="${BLOSSOM_RUNNER_ALLOWED_ACTORS:-${repo%%/*}}"

lower() { printf '%s' "$1" | tr '[:upper:]' '[:lower:]'; }
deny() {
    echo "::error::runner guard: job rejected: $*"
    echo "runner guard: workflow_ref=${GITHUB_WORKFLOW_REF:-?} ref=${GITHUB_REF:-?} event=${GITHUB_EVENT_NAME:-?} actor=${GITHUB_TRIGGERING_ACTOR:-${GITHUB_ACTOR:-?}}" >&2
    exit 1
}

[[ -n "$repo" ]] || deny "GITHUB_REPOSITORY not set"

expected_ref="refs/heads/$branch"
workflow_ok=""
IFS=',' read -ra wf_list <<<"$workflows"
for wf in "${wf_list[@]}"; do
    wf="${wf//[[:space:]]/}"
    [[ -n "$wf" && "$(lower "${GITHUB_WORKFLOW_REF:-}")" == "$(lower "$repo/$wf@$expected_ref")" ]] && workflow_ok="$repo/$wf@$expected_ref"
done
[[ -n "$workflow_ok" ]] || deny "only $workflows from $expected_ref may run on this runner"
expected_workflow="$workflow_ok"
[[ "${GITHUB_REF:-}" == "$expected_ref" ]] || deny "ref must be $expected_ref"
case "${GITHUB_EVENT_NAME:-}" in
    push | workflow_dispatch | schedule) ;;
    *) deny "event ${GITHUB_EVENT_NAME:-unset} not allowed" ;;
esac

actor="$(lower "${GITHUB_TRIGGERING_ACTOR:-${GITHUB_ACTOR:-}}")"
ok=""
# Zeitpläne laufen nur aus der Workflow-Datei der Default-Branch (oben geprüft); ihr „Actor“
# ist der letzte Bearbeiter des Zeitplans, nicht jemand, der etwas auslöst.
[[ "${GITHUB_EVENT_NAME:-}" == schedule ]] && ok=1
IFS=',' read -ra list <<<"$allowed"
for a in "${list[@]}"; do
    a="$(lower "${a//[[:space:]]/}")"
    [[ -n "$a" && "$a" == "$actor" ]] && ok=1
done
[[ -n "$ok" ]] || deny "actor ${actor:-unset} not in allowed list ($allowed)"

# Cross-check the ref against the event payload the runner wrote.
if [[ -n "${GITHUB_EVENT_PATH:-}" && -r "$GITHUB_EVENT_PATH" ]] && command -v python3 >/dev/null; then
    payload_ref="$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1])).get("ref") or "")' "$GITHUB_EVENT_PATH" 2>/dev/null || true)"
    [[ -z "$payload_ref" || "$payload_ref" == "$expected_ref" || "$payload_ref" == "$branch" ]] \
        || deny "event payload ref $payload_ref does not match"
fi

echo "runner guard: ok ($expected_workflow, ${GITHUB_EVENT_NAME}, $actor)"
