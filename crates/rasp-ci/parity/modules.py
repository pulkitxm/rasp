import concurrent.futures
import io
import re
import sys
import urllib.request
import zipfile
from pathlib import Path

PROXY = "https://proxy.golang.org"
MAX_SIZE = 2_000_000
WANTED = re.compile(
    r"(^|/)(\.github/.*\.ya?ml|action\.ya?ml|[^/]*Dockerfile[^/]*|[^/]*Containerfile[^/]*"
    r"|[^/]*\.(sh|bash|ksh)|\.hadolint\.ya?ml|\.shellcheckrc)$",
    re.IGNORECASE,
)


def escaped(text):
    return re.sub("[A-Z]", lambda found: "!" + found.group().lower(), text)


def fetch(corpus, module, version):
    target = corpus / module.replace("/", "__")
    if (target / ".done").exists():
        return 0
    url = f"{PROXY}/{escaped(module)}/@v/{escaped(version)}.zip"
    with urllib.request.urlopen(url, timeout=60) as response:
        archive = zipfile.ZipFile(io.BytesIO(response.read()))
    count = 0
    for info in archive.infolist():
        name = info.filename.removeprefix(f"{module}@{version}/")
        if (
            info.file_size > MAX_SIZE
            or not WANTED.search(name)
            or ".." in Path(name).parts
            or name.startswith("/")
        ):
            continue
        path = target / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(archive.read(info))
        count += 1
    (target / ".git").mkdir(parents=True, exist_ok=True)
    (target / ".git" / "HEAD").touch()
    (target / ".commit").write_text(version)
    (target / ".done").touch()
    return count


def main():
    corpus = Path(sys.argv[1]).expanduser()
    lines = Path(__file__).with_name("modules.tsv").read_text().splitlines()
    modules = [line.split("\t") for line in lines]
    with concurrent.futures.ThreadPoolExecutor(8) as pool:
        counts = pool.map(lambda module: fetch(corpus, *module), modules)
        print(f"{sum(counts)} files of {len(modules)} modules")


if __name__ == "__main__":
    main()
