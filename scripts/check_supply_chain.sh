#!/usr/bin/env bash
#
# Assert the supply-chain hardening is IN FORCE, not merely written down.
#
# Why this exists: `.npmrc` carried `enable-pre-post-scripts=false` for an unknown
# length of time and it was doing nothing. pnpm 11 does not read that key from
# `.npmrc` (`pnpm config get` returned `undefined`) while npm did see it and warned
# that it "will stop working in the next major version of npm" -- so the repo had a
# security setting that protected nothing and was on course to break `npm` and
# `npx` outright. Nobody noticed, because:
#
#   * npm calls a pnpm key in .npmrc "unknown" and continues;
#   * pnpm ignores a key it does not recognise in pnpm-workspace.yaml SILENTLY --
#     no warning for a typo, and none for kebab-case where camelCase is required.
#
# Both halves of that fail OPEN. Reading the files therefore cannot tell you
# whether you are protected; only asking the tool can, which is what this does.
# `pnpm config get` is the right oracle precisely because it is what returned
# `undefined` for the broken arrangement.
#
# Deliberately: pure bash + pnpm/npm only. No dependency, and above all no
# `npx`/`pnpm dlx` -- a script that fetches a package in order to check that we do
# not fetch packages would be self-defeating (see "the npx hole" in AGENTS.md).
#
# Exit codes: 0 all checks passed, 1 at least one failed.

set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# Guarded explicitly: this script runs without `set -e` (so one failing check
# cannot hide the others), which means an unguarded `cd` would carry on and
# silently check the wrong directory's configuration.
cd "$ROOT" || { echo "error: cannot enter repo root $ROOT" >&2; exit 1; }

# The 3-day quarantine floor, in minutes, as required by the user 2026-08-06.
# Raising this is fine; lowering it is what this constant exists to prevent.
MIN_RELEASE_AGE_FLOOR=4320

CHECKS=0
FAILURES=0
SKIPPED=0

pass() { CHECKS=$((CHECKS + 1)); printf '  ok    %s\n' "$1"; }
skip() { SKIPPED=$((SKIPPED + 1)); printf '  skip  %s\n' "$1"; }

fail() { # fail <what> <why...>
  CHECKS=$((CHECKS + 1))
  FAILURES=$((FAILURES + 1))
  printf '  FAIL  %s\n' "$1"
  shift
  while [[ $# -gt 0 ]]; do printf '        %s\n' "$1"; shift; done
}

# pnpm's own resolved view of a setting. Prints `undefined` when pnpm does not
# have it -- which is exactly the symptom of a key in the wrong file.
pnpm_setting() { # pnpm_setting <camelCaseKey>
  pnpm config get "$1" 2>/dev/null | tr -d '\r'
}

echo "supply-chain hardening check"
echo "pnpm $(pnpm --version 2>/dev/null || echo '?')  npm $(npm --version 2>&1 | grep -v warn || echo '?')"
echo

# --------------------------------------------------------- the package manager itself
#
# Every assertion below is version-specific -- pnpm's defaults, its config file
# precedence and its spelling of these keys have all changed across majors -- so
# "which pnpm" is a precondition, not trivia. This is not hypothetical: the system
# pnpm here is 11.20.0 while package.json pins 11.9.0, so a check run outside
# corepack's activation is measuring a different program than the repo uses.

pinned="$(sed -n 's/.*"packageManager"[[:space:]]*:[[:space:]]*"pnpm@\([^+"]*\).*/\1/p' package.json)"
running="$(pnpm --version 2>/dev/null)"
if [[ -z "$pinned" ]]; then
  fail "package.json declares no packageManager" \
    "Without the pin, every machine resolves its own pnpm and the settings below" \
    "mean whatever that version happens to make them mean."
elif [[ "$pinned" == "$running" ]]; then
  pass "pnpm $running matches the packageManager pin (corepack is active)"
else
  fail "pnpm $running is running, but package.json pins $pinned" \
    "The hardening below was verified against $pinned. Defaults and key names have" \
    "changed across pnpm majors, so this is not cosmetic." \
    "Fix: corepack enable"
fi

# ---------------------------------------------------------------- pre/post hooks

want="false"
got="$(pnpm_setting enablePrePostScripts)"
if [[ "$got" == "$want" ]]; then
  pass "enablePrePostScripts=$want (pre/post hooks around our own scripts are off)"
elif [[ "$got" == "undefined" ]]; then
  fail "enablePrePostScripts is UNDEFINED as far as pnpm is concerned" \
    "This is the original bug: the key is missing, misspelled, kebab-case, or" \
    "sitting in .npmrc where pnpm 11 will not read it." \
    "Fix: pnpm-workspace.yaml must contain, in camelCase:" \
    "  enablePrePostScripts: false"
else
  fail "enablePrePostScripts is '$got', expected '$want'" \
    "Set it to false in pnpm-workspace.yaml."
fi

# ------------------------------------------------------------------- quarantine

got="$(pnpm_setting minimumReleaseAge)"
if [[ "$got" == "undefined" || -z "$got" ]]; then
  fail "minimumReleaseAge is not set" \
    "Without it, a version published seconds ago installs immediately, which is" \
    "the exact window the ChainDrop/Shai-Hulud class of attack lives in." \
    "Fix: pnpm-workspace.yaml -> minimumReleaseAge: $MIN_RELEASE_AGE_FLOOR"
elif [[ ! "$got" =~ ^[0-9]+$ ]]; then
  fail "minimumReleaseAge is '$got', which is not a whole number of minutes"
elif [[ "$got" -lt "$MIN_RELEASE_AGE_FLOOR" ]]; then
  fail "minimumReleaseAge is $got minutes, below the ${MIN_RELEASE_AGE_FLOOR}-minute floor" \
    "The floor is 3 days ($MIN_RELEASE_AGE_FLOOR minutes). Raising it is fine; this is lower." \
    "Fix: pnpm-workspace.yaml -> minimumReleaseAge: $MIN_RELEASE_AGE_FLOOR"
else
  pass "minimumReleaseAge=$got minutes ($((got / 1440)) days, floor is $((MIN_RELEASE_AGE_FLOOR / 1440)))"
fi

# The check above is NOT sufficient on its own, and finding that out is why this
# second one exists: `pnpm config get minimumReleaseAge` returns 4320 in a
# directory with no configuration at all, because 4320 is pnpm 11's own default.
# So the check passed with the setting deleted from pnpm-workspace.yaml -- vacuous
# in exactly the way the enable-pre-post-scripts bug was.
#
# Asking the tool is still the right oracle for "is it in force"; it just cannot
# answer "is it ours". Relying on a default means a pnpm upgrade that lowers or
# drops it silently removes the quarantine, so the value must also be pinned here
# in the repo, where a diff shows it changing.
if grep -qE '^[[:space:]]*minimumReleaseAge:[[:space:]]*[0-9]+' pnpm-workspace.yaml 2>/dev/null; then
  pass "minimumReleaseAge is pinned in pnpm-workspace.yaml, not inherited from pnpm's default"
else
  fail "minimumReleaseAge is not declared in pnpm-workspace.yaml" \
    "It currently resolves to '$got' only because that is pnpm's built-in default." \
    "A pnpm upgrade that changes that default would silently shorten or remove the" \
    "quarantine, with no diff anywhere in this repo." \
    "Fix: pnpm-workspace.yaml -> minimumReleaseAge: $MIN_RELEASE_AGE_FLOOR"
fi

# An exclusion is a deliberate hole in the floor above. Not an error -- it is a
# supported escape hatch -- but it must never become permanent by being forgotten,
# so it is reported every run.
got="$(pnpm_setting minimumReleaseAgeExclude)"
if [[ "$got" == "undefined" || -z "$got" || "$got" == "[]" ]]; then
  pass "minimumReleaseAgeExclude is empty (no package is bypassing the quarantine)"
else
  printf '  NOTE  %s\n' "minimumReleaseAgeExclude is ACTIVE, bypassing the quarantine for:"
  printf '%s\n' "$got" | sed 's/^/          /'
  printf '        %s\n' "Delete each entry once that version has aged past the floor."
fi

# ------------------------------------------------------- dependency build scripts

got="$(pnpm_setting onlyBuiltDependencies)"
if [[ "$got" == "undefined" || -z "$got" ]]; then
  # Not a failure: pnpm blocks unapproved dependency build scripts by DEFAULT and
  # fails loudly with ERR_PNPM_IGNORED_BUILDS (verified against a local fixture),
  # so an absent allowlist is the strictest state, not an unprotected one.
  pass "onlyBuiltDependencies is empty -- no dependency may run a build script"
else
  pass "onlyBuiltDependencies is an explicit allowlist:"
  printf '%s\n' "$got" | sed 's/^/          /'
  printf '        %s\n' "Every entry is a package permitted to execute code at install time." \
    "Re-justify each one when you touch this file; pnpm approve-builds adds them," \
    "but nothing removes them."
fi

# ---------------------------------------------------- .npmrc holds no pnpm-only keys
#
# The direct behavioural check for the reported symptom: any pnpm-only key left in
# .npmrc makes npm print "Unknown project config", which npm says becomes a hard
# failure in its next major. Ask npm, rather than pattern-matching the file, so
# this stays correct as npm's vocabulary changes.

if ! command -v npm >/dev/null 2>&1; then
  skip "npm not installed: cannot confirm .npmrc is free of pnpm-only keys"
else
  unknown="$(npm config get registry 2>&1 >/dev/null | grep -i 'Unknown project config' || true)"
  if [[ -z "$unknown" ]]; then
    pass "npm reports no unknown config (nothing pnpm-only is left in .npmrc)"
  else
    fail "npm does not recognise a key in .npmrc" \
      "$unknown" \
      "npm says this will stop working in its next major version, so it is a" \
      "future hard failure of npm and npx, not a cosmetic warning." \
      "A pnpm-only setting belongs in pnpm-workspace.yaml, in camelCase --" \
      "and note it is NOT in force while it sits in .npmrc."
  fi
fi

# --------------------------------------------------------------------- lockfile
#
# minimumReleaseAge governs what may ENTER the lockfile. It says nothing about a
# tree installed before the setting existed, so the lockfile's presence is worth
# asserting: it is what pins the versions that were actually vetted.

if [[ -f "$ROOT/pnpm-lock.yaml" ]]; then
  pass "pnpm-lock.yaml present (installs are pinned; use --frozen-lockfile in CI)"
else
  fail "pnpm-lock.yaml is missing" \
    "Without it every install re-resolves, so the quarantine is the only thing" \
    "standing between the repo and a freshly published version."
fi

# ----------------------------------------------------------------------- report

echo
if [[ "$FAILURES" -eq 0 ]]; then
  printf 'supply chain: %d checks passed, %d skipped\n' "$CHECKS" "$SKIPPED"
  exit 0
fi
printf 'supply chain: %d of %d checks FAILED (%d skipped)\n' "$FAILURES" "$CHECKS" "$SKIPPED"
echo
echo "The settings above are not advisory. Until they pass, an install can pull a" >&2
echo "version published minutes ago and let it execute code on this machine." >&2
exit 1
