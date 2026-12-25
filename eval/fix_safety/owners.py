import argparse
import hashlib
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

STEPS = [
    ["check", "--fix"],
    ["spell", "--fix"],
    ["fmt"],
    ["lint", "--fix"],
    ["deadcode", "--fix"],
    ["check", "--fix"],
]
PLAIN = {
    "sops.yaml": "# recieve  \na:   recieve  \nb:\n- 'teh'   \n",
    "sops.json": '{"a":   "recieve","b": ["teh"]}',
    "sops.env": "A=recieve  \nB=teh\n",
    "sops.ini": "[a]\nb   = recieve\n",
}
LOOSE = "recieve teh value  \r\nlast line without an end  "


class Project:
    def __init__(self, root, rasp, home):
        self.root, self.rasp, self.home = root, rasp, home
        self.proofs = []

    def run(self, *command, text=None, check=True):
        done = subprocess.run(
            command,
            cwd=self.root,
            input=text,
            capture_output=True,
            timeout=300,
            check=False,
            env={
                **os.environ,
                "GNUPGHOME": str(self.home / "gpg"),
                "SOPS_AGE_KEY_FILE": str(self.home / "age.txt"),
                "NO_COLOR": "1",
                "RASP_OFFLINE": "1",
                "RASP_NO_CACHE": "1",
            },
        )
        if check and done.returncode != 0:
            raise RuntimeError(f"{command}: {done.stderr.decode(errors='replace')}")
        return done

    def write(self, name, text):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(text if isinstance(text, bytes) else text.encode())
        return path

    def prove(self, name, *command):
        self.proofs.append((name, command, self.run(*command).stdout))


def sops(project):
    if not shutil.which("sops") or not shutil.which("age-keygen"):
        return ["sops"]
    project.run("age-keygen", "-o", str(project.home / "age.txt"))
    key = (
        project.run("age-keygen", "-y", str(project.home / "age.txt"))
        .stdout.decode()
        .strip()
    )
    for name, text in PLAIN.items():
        path = project.write(name, text)
        sealed = project.run(
            "sops", "encrypt", "--age", key, "--unencrypted-regex", "^b$", name
        ).stdout
        path.write_bytes(sealed.rstrip(b"\n") + b"  " if name != "sops.env" else sealed)
        project.prove(f"sops {name}", "sops", "decrypt", name)
    return []


def ansible(project):
    if not shutil.which("ansible-vault"):
        return ["ansible-vault"]
    secret = str(project.write("../home/password", "synthetic"))
    whole = project.write("group_vars/all/vault.yml", "a:   recieve  \nb: teh")
    project.run("ansible-vault", "encrypt", "--vault-password-file", secret, str(whole))
    whole.write_bytes(whole.read_bytes().rstrip(b"\n"))
    project.prove(
        "ansible-vault file",
        "ansible-vault",
        "view",
        "--vault-password-file",
        secret,
        str(whole),
    )
    inline = project.run(
        "ansible-vault",
        "encrypt_string",
        "--vault-password-file",
        secret,
        "--name",
        "secret",
        "recieve  ",
    ).stdout
    play = b"- hosts:   localhost\n  gather_facts: no\n  vars:\n    teh:   1  \n"
    play += b"".join(b"    " + line for line in inline.splitlines(keepends=True))
    play += b"  tasks:\n  - debug:\n      msg:   '[{{ secret }}]'  \n"
    project.write("play.yml", play)
    project.prove(
        "ansible-vault !vault",
        "ansible-playbook",
        "-i",
        "localhost,",
        "-c",
        "local",
        "--vault-password-file",
        secret,
        "play.yml",
    )
    return []


def gpg(project):
    if not shutil.which("gpg"):
        return ["gpg"]
    (project.home / "gpg").mkdir(mode=0o700)
    quiet = [
        "gpg",
        "--batch",
        "--yes",
        "--quiet",
        "--pinentry-mode",
        "loopback",
        "--passphrase",
        "",
    ]
    project.run(
        *quiet,
        "--quick-generate-key",
        "Test <test@example.com>",
        "default",
        "default",
        "never",
    )
    project.write("signed.md", LOOSE)
    project.run(*quiet, "--armor", "--detach-sign", "signed.md")
    project.prove(
        "gpg detached", "gpg", "--batch", "--verify", "signed.md.asc", "signed.md"
    )
    project.write("notes.txt", "recieve teh value\n- a dash  \n")
    clear = project.run(*quiet, "--clearsign", "--output", "-", "notes.txt").stdout
    project.write("ANNOUNCE", clear.rstrip(b"\n"))
    project.prove("gpg clearsigned", "gpg", "--batch", "--verify", "ANNOUNCE")
    sealed = project.run(
        *quiet,
        "--armor",
        "--recipient",
        "test@example.com",
        "--encrypt",
        "--output",
        "-",
        "notes.txt",
    ).stdout
    script = (
        b"#!/bin/sh\n# teh  \ngpg --batch --quiet --decrypt <<'EOF'\n"
        + sealed
        + b"EOF\n"
    )
    project.write("open.sh", script)
    project.prove("gpg message in a here-document", "sh", "open.sh")
    return []


def checksums(project):
    lines = []
    for name in [
        "dist.txt",
        "assets/a b.css",
        "assets/lib.js",
        "assets/data.json",
        "assets/tool.py",
    ]:
        text = {
            ".css": "a{color:red}  ",
            ".js": "var teh = !!a;  \r\nif (!!teh) {}",
            ".json": '{"a":1,   "recieve": 2}  ',
            ".py": "import os\nx = 'recieve'  ",
        }.get(Path(name).suffix, LOOSE)
        data = project.write(name, text).read_bytes()
        lines.append(f"{hashlib.sha256(data).hexdigest()}  {name}\n")
    project.write("SHA256SUMS", "".join(lines))
    project.prove("sha256sum", "sha256sum", "--check", "SHA256SUMS")
    script = project.write("install.sh", "echo recieve  \necho   teh").read_bytes()
    project.write(
        "install.sh.sha256", f"{hashlib.sha256(script).hexdigest()}  install.sh"
    )
    project.prove("sha256sum sidecar", "sha256sum", "--check", "install.sh.sha256")
    return []


def keys(project):
    if not shutil.which("openssl"):
        return ["openssl"]
    made = [
        "openssl",
        "req",
        "-x509",
        "-newkey",
        "rsa:2048",
        "-nodes",
        "-subj",
        "/CN=example.com",
        "-days",
        "30",
    ]
    project.run(*made, "-keyout", "key.pem", "-out", "cert.pem", "-text")
    project.prove(
        "openssl certificate",
        "openssl",
        "x509",
        "-in",
        "cert.pem",
        "-noout",
        "-fingerprint",
    )
    project.prove(
        "openssl key", "openssl", "rsa", "-in", "key.pem", "-noout", "-modulus"
    )
    pem = (project.root / "cert.pem").read_text()
    pem = pem[pem.index("-----BEGIN") :]
    project.write(
        "config.yml",
        "teh:   1  \ncert: |\n" + "".join(f"  {line}  \n" for line in pem.splitlines()),
    )
    code = (
        "import sys, yaml; sys.stdout.write(yaml.safe_load(open('config.yml'))['cert'])"
    )
    project.prove("certificate in YAML", "python3", "-I", "-c", code)
    return []


def patches(project):
    if not shutil.which("patch"):
        return ["patch"]
    project.write("patched/a.golden", "one  \n\ntwo\n")
    patch = "--- a.golden\n+++ a.golden\n@@ -1,3 +1,3 @@\n one  \n \n-two\n+teh  \n"
    project.write("change.patch", patch)
    project.prove(
        "patch", "patch", "--dry-run", "-d", "patched", "-i", "../change.patch"
    )
    return []


def main():
    parser = argparse.ArgumentParser(
        description="Fix files, then ask the program that owns each format whether it still accepts them"
    )
    parser.add_argument("--rasp", default="rasp")
    options = parser.parse_args()
    rasp = shutil.which(options.rasp)
    if not rasp:
        parser.error(f"no such program: {options.rasp}")
    with tempfile.TemporaryDirectory() as folder:
        home, root = Path(folder, "home"), Path(folder, "project")
        home.mkdir()
        root.mkdir()
        project = Project(root, Path(rasp).resolve(), home)
        project.run("git", "init", "-q")
        project.write("free.txt", "recieve  ")
        missing = [
            name
            for kind in (sops, ansible, gpg, checksums, keys, patches)
            for name in kind(project)
        ]
        bad = set()
        for step in STEPS:
            code = project.run(project.rasp, *step, check=False).returncode
            for name, command, before in project.proofs:
                done = project.run(*command, check=False)
                if name not in bad and (done.returncode != 0 or done.stdout != before):
                    bad.add(name)
                    print(
                        f"BROKEN by rasp {' '.join(step)}: {name}: {done.stderr.decode(errors='replace').strip()[:200]}"
                    )
            if code not in (0, 1):
                print(f"rasp {' '.join(step)} ended with {code}")
        if project.run("cat", "free.txt").stdout != b"receive\n":
            bad.add("the free file was not fixed")
        for name in missing:
            print(f"SKIPPED: {name} is not installed")
        print(f"{len(project.proofs) - len(bad)} of {len(project.proofs)} proofs hold")
        return 1 if bad or missing else 0


if __name__ == "__main__":
    sys.exit(main())
