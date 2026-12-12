from pathlib import Path
import os
import re
import subprocess
import sys

ARCHIVE = re.compile(
    r"[._-]?(?:(?:exec|implementation|work|agent|design|active|archived)[-_ ]?)?"
    r"(?:plans?|planning|archives?|archived|pr[-_ ]screenshots?|計畫|計劃|封存)"
    r"(?:[-_ ]\d{4})?", re.I
)
DOCUMENT = re.compile(r"\.(?:md|mdc|markdown|mdx)$|(?:^|/)\.(?:cursor|windsurf)rules$", re.I)
TRACKERS = ("docs/local-issues/", "docs/tournament/tickets/")


def check(files):
    for path in sorted(files):
        if any(ARCHIVE.fullmatch(part) for part in Path(path).parts[:-1]):
            yield f"no-plans: {path}"

    docs = {path for path in files if DOCUMENT.search(path)}
    if "AGENTS.md" not in docs:
        yield "missing AGENTS.md"
        return
    if Path("AGENTS.md").stat().st_size > 1200:
        yield "root-budget: AGENTS.md > 1200 bytes"
    if sum(Path(p).stat().st_size for p in docs if not p.startswith(TRACKERS)) > 4096:
        yield "context-budget: non-ticket documents > 4096 bytes"

    pending = ["AGENTS.md"]
    seen = set()
    while pending:
        path = pending.pop()
        if path in seen:
            continue
        seen.add(path)
        for link in re.findall(r"\]\(([^)\s#]+)(?:#[^)]*)?\)", Path(path).read_text()):
            if re.match(r"\w+:", link):
                continue
            target = os.path.normpath(Path(path).parent / link)
            if target not in files:
                yield f"broken-link: {path} -> {link}"
            elif target in docs:
                pending.append(target)
    for path in sorted(docs - seen):
        yield f"unlinked-context: {path}"


if __name__ == "__main__":
    tracked = subprocess.check_output(["git", "ls-files", "-z"]).decode().split("\0")
    errors = list(check({p for p in tracked if p and os.path.lexists(p)}))
    if errors:
        sys.exit("\n".join(errors))
