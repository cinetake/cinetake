"""Owned generated X9 CLI acceptance; no build, GUI, network or user-state access."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time
import zipfile
from html.parser import HTMLParser


TICKS = 705_600_000
ASSETS = {"index.html", "player.js", "player.css", "training.js", "training.css", "video.mp4"}
QUESTIONS = [
    {"id": "1", "time": 2, "correct": 1,
     "prompt": "One <img src=x onerror=alert(1)> & \u03a9",
     "choices": ["Wrong <choice>", "Right & safe"],
     "good": "Correct <one>", "bad": "Incorrect & one"},
    {"id": "2", "time": 4, "correct": 0, "prompt": "Two </script> plain",
     "choices": ["Right two", "Wrong two"],
     "good": "Correct two", "bad": "Incorrect two"},
]


def require(condition, message):
    if not condition:
        raise AssertionError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def write_json(path, value):
    with path.open("x", encoding="utf-8", newline="\n") as output:
        json.dump(value, output, ensure_ascii=True, indent=2)
        output.write("\n")


class Element:
    def __init__(self, tag, attrs=None):
        self.tag, self.attrs, self.children = tag, dict(attrs or []), []

    def text(self):
        return "".join(child if isinstance(child, str) else child.text() for child in self.children)

    def all(self):
        yield self
        for child in self.children:
            if isinstance(child, Element):
                yield from child.all()

    def one(self, predicate):
        found = [node for node in self.all() if predicate(node)]
        require(len(found) == 1, "expected one matching HTML element, got " + str(len(found)))
        return found[0]


class Document(HTMLParser):
    VOID = {"area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"}

    def __init__(self, html):
        super().__init__(convert_charrefs=True)
        self.root = Element("document")
        self.stack = [self.root]
        self.feed(html)
        self.close()

    def handle_starttag(self, tag, attrs):
        require(len(dict(attrs)) == len(attrs), "duplicate HTML attribute")
        node = Element(tag, attrs)
        self.stack[-1].children.append(node)
        if tag not in self.VOID:
            self.stack.append(node)

    def handle_endtag(self, tag):
        require(len(self.stack) > 1 and self.stack[-1].tag == tag, "unexpected HTML closing tag: " + tag)
        self.stack.pop()

    def handle_data(self, value):
        self.stack[-1].children.append(value)


def check_fixture(source, repo):
    target = (repo / "target").resolve(strict=True)
    require(source.parent.parent == target and source.parent.name.startswith("training-generated-"),
            "only a direct target/training-generated-* fixture is admitted")
    require(source.name == "generated.ctproj" and source.stat().st_size <= 1024 * 1024,
            "unexpected generated project name or size")
    marker_path = source.parent / "en" / ".training-fixture.json"
    require(marker_path.stat().st_size <= 64 * 1024, "fixture marker too large")
    marker = json.loads(marker_path.read_text(encoding="utf-8"))
    require(marker["fixture"] in {"generated-training-v1", "generated-training-v2", "generated-training-v3"}
            and marker["language"] == "en",
            "expected Root's generated training fixture")
    questions = QUESTIONS if marker["fixture"] == "generated-training-v1" else [
        QUESTIONS[0], QUESTIONS[1] | {"prompt": "Two </script> plain\nSecond line"},
    ]
    original = source.read_bytes()
    data = json.loads(original)
    require(data["version"] == 20 and data["media"] == [], "only schema20 generated primitives")
    require(data["settings"]["canvas"] == [64, 48], "fixture canvas")
    require(data["settings"].get("watermark") is None, "no external watermark")
    clips = [clip for track in data["timeline"]["tracks"] for clip in track["clips"]]
    require(len(clips) == 1 and clips[0]["source"] == {"Color": [24, 64, 112, 255]}, "one exact color clip")
    require(clips[0]["start"] == 0 and clips[0]["duration"] == 8 * TICKS, "whole fixture duration8s")
    require(clips[0].get("effects", {}).get("lut") is None, "no external LUT")
    require(clips[0].get("cursor", {}).get("replacement") is None, "no external cursor image")
    training = data["training"]
    require(training["pass_percent"] == 75 and len(training["questions"]) == 2, "fixture quiz inventory")
    for actual, expected in zip(training["questions"], questions):
        require(actual == {"id": int(expected["id"]), "time": expected["time"] * TICKS,
                           "prompt": expected["prompt"], "choices": expected["choices"],
                           "correct": expected["correct"], "correct_feedback": expected["good"],
                           "incorrect_feedback": expected["bad"]}, "literal question source")
    require(training["hotspots"] == [{"id": 3, "label": "Jump <literal>", "start": TICKS,
            "end": 5 * TICKS, "target": 6 * TICKS, "rect": [0.25, 0.2, 0.3, 0.25]}], "literal hotspot source")
    return original, questions


def check_html(raw, questions):
    doc = Document(raw.decode("utf-8")).root
    nodes = list(doc.all())
    require(not any(n.tag == "img" for n in nodes), "authored image-like text became markup")
    require([n.attrs.get("src") for n in nodes if n.tag == "script"] == ["player.js", "training.js"],
            "only the two local player scripts")
    root = doc.one(lambda n: n.attrs.get("id") == "training")
    require(root.attrs["data-pass-percent"] == "75", "pass threshold")
    template = doc.one(lambda n: n.attrs.get("id") == "training-data")
    articles = [n for n in template.all() if n.tag == "article"]
    require(len(articles) == 2, "question count")
    for article, expected in zip(articles, questions):
        require(article.attrs["data-question-id"] == expected["id"], "stable string ID")
        require(float(article.attrs["data-question-time"]) == expected["time"], "whole-export question time")
        require(int(article.attrs["data-correct"]) == expected["correct"], "correct answer")
        for cls, text in [("question-prompt", expected["prompt"]), ("feedback-correct", expected["good"]),
                          ("feedback-incorrect", expected["bad"])]:
            require(article.one(lambda n: n.attrs.get("class") == cls).text() == text, "literal " + cls)
        choices = article.one(lambda n: n.attrs.get("class") == "question-choices")
        require([n.text() for n in choices.all() if n.tag == "li"] == expected["choices"], "literal choices")
    hotspot = doc.one(lambda n: "data-hotspot-id" in n.attrs)
    require(hotspot.attrs["data-hotspot-id"] == "3" and hotspot.text() == "Jump <literal>", "hotspot ID/label")
    for key, value in {"start": 1, "end": 5, "target": 6}.items():
        require(float(hotspot.attrs["data-hotspot-" + key]) == value, "whole-export hotspot " + key)
    require([float(hotspot.attrs["data-" + key]) for key in ["x", "y", "width", "height"]]
            == [0.25, 0.2, 0.3, 0.25], "hotspot rectangle")
    captions = [n for n in nodes if "data-caption-start" in n.attrs]
    require(len(captions) == 1 and captions[0].text() == "Caption <literal>", "literal soft caption")
    require(float(captions[0].attrs["data-caption-start"]) == 2
            and float(captions[0].attrs["data-caption-end"]) == 3, "whole-export caption clock")
    chapters = [n for n in nodes if "data-start" in n.attrs]
    require([(float(n.attrs["data-start"]), float(n.attrs["data-end"]), n.text()) for n in chapters]
            == [(1, 5, "Beginning"), (5, 8, "Later & <literal>")], "whole-export canonical chapters")


def run_child(executable, arguments, name, evidence, state, timeout, env):
    command = [str(executable), *map(str, arguments)]
    write_json(evidence / (name + ".command.json"), command)
    started = time.monotonic()
    with (evidence / (name + ".stdout")).open("xb") as out, (evidence / (name + ".stderr")).open("xb") as err:
        child = subprocess.Popen(command, cwd=state, env=env, stdin=subprocess.DEVNULL, stdout=out, stderr=err,
                                 creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        timed_out = False
        try:
            code = child.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            timed_out = True
            child.kill()  # This Popen's owned child only; never a process-name kill.
            code = child.wait(timeout=10)
    result = {"exit_code": code, "seconds": time.monotonic() - started, "timed_out": timed_out, "pid": child.pid}
    write_json(evidence / (name + ".result.json"), result)
    require(not timed_out, name + " timed out; owned child killed and reaped")
    return code


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", type=Path, required=True)
    parser.add_argument("--project", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    parser.add_argument("--ffprobe", type=Path)
    parser.add_argument("--timeout", type=int, default=120)
    args = parser.parse_args()
    require(10 <= args.timeout <= 180, "timeout must be10..180seconds")
    repo = Path(__file__).resolve().parents[2]
    source, cli = args.project.resolve(strict=True), args.cli.resolve(strict=True)
    original, questions = check_fixture(source, repo)
    ffprobe = args.ffprobe
    if ffprobe is None:
        folder = os.environ.get("FFMPEG_BIN")
        if not folder and os.environ.get("FFMPEG_DIR"):
            folder = str(Path(os.environ["FFMPEG_DIR"]) / "bin")
        require(bool(folder), "supply --ffprobe or an existing FFMPEG_BIN/FFMPEG_DIR")
        ffprobe = Path(folder) / ("ffprobe.exe" if os.name == "nt" else "ffprobe")
    ffprobe = ffprobe.resolve(strict=True)
    evidence = args.evidence.absolute()
    require(not evidence.exists(), "evidence directory must be fresh")
    require(evidence.parent.resolve(strict=True).is_relative_to((repo / "target").resolve()),
            "evidence must be inside the owned target tree")
    evidence.mkdir()
    state = evidence / "state"
    state.mkdir()
    env = os.environ.copy()
    for key in ["APPDATA", "LOCALAPPDATA", "TEMP", "TMP", "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME"]:
        directory = state / key.lower()
        directory.mkdir()
        env[key] = str(directory)
    copy = evidence / "generated.ctproj"
    copy.write_bytes(original)
    output = evidence / "training-cli.zip"
    arguments = ["export", copy, output, "--delivery", "html", "--software", "--audio", "none",
                 "--resolution", "64x48", "--fps", "10", "--captions", "soft"]
    write_json(evidence / "started.json", {"cli": str(cli), "cli_sha256": sha(cli.read_bytes()),
               "source": str(source), "source_sha256": sha(original), "ffprobe": str(ffprobe),
               "scope": "actual whole0..8 CLI; range1..7 remains separate library/browser acceptance"})
    try:
        require(run_child(cli, arguments, "export", evidence, state, args.timeout, env) == 0, "CLI export failed")
        archive_bytes = output.read_bytes()
        require(len(archive_bytes) <= 32 * 1024 * 1024, "generated ZIP exceeded bound")
        extracted = evidence / "bundle"
        extracted.mkdir()
        assets = {}
        with zipfile.ZipFile(output) as archive:
            names = archive.namelist()
            require(len(names) == 6 and set(names) == ASSETS, "exact six unique training ZIP assets")
            require(sum(i.file_size for i in archive.infolist()) <= 32 * 1024 * 1024, "expanded ZIP bound")
            for entry in archive.infolist():
                require(not entry.is_dir() and (entry.external_attr >> 16) & 0o170000 != 0o120000, "no archive links")
                data = archive.read(entry)  # Standard ZIP CRC verification; names are exact allowlisted leaves.
                require(data, "empty asset")
                (extracted / entry.filename).write_bytes(data)
                assets[entry.filename] = {"bytes": len(data), "sha256": sha(data)}
        check_html((extracted / "index.html").read_bytes(), questions)
        probe_args = ["-v", "error", "-show_streams", "-show_format", "-of", "json", extracted / "video.mp4"]
        require(run_child(ffprobe, probe_args, "probe", evidence, state, 30, env) == 0, "ffprobe failed")
        probe = json.loads((evidence / "probe.stdout").read_text(encoding="utf-8"))
        videos = [s for s in probe["streams"] if s["codec_type"] == "video"]
        require(len(videos) == 1 and not any(s["codec_type"] == "audio" for s in probe["streams"]), "one video, no audio")
        video = videos[0]
        require(video["codec_name"] == "h264" and [video["width"], video["height"]] == [64, 48], "H26464x48")
        require(video["avg_frame_rate"] == "10/1" and float(video["duration"]) == 8.0, "10fps/8s whole CLI video")
        require(int(video["nb_frames"]) == 80, "80 encoded frames")
        require(run_child(cli, arguments, "no-clobber", evidence, state, args.timeout, env) != 0, "existing output was accepted")
        require(output.read_bytes() == archive_bytes, "existing ZIP bytes changed")
        require(source.read_bytes() == original and copy.read_bytes() == original, "source project bytes changed")
        write_json(evidence / "passed.json", {"status": "passed", "zip_sha256": sha(archive_bytes), "assets": assets,
                   "source_sha256": sha(original), "whole_range_seconds": [0, 8], "questions_seconds": [2, 4],
                   "hotspot_seconds": [1, 5, 6], "limits": "CLI and metadata only; no browser interaction/pixel or1..7 CLI claim"})
        print("TRAINING_CLI_EVIDENCE=" + str(evidence))
    except BaseException as error:
        write_json(evidence / "failed.json", {"type": type(error).__name__, "error": str(error),
                   "source_unchanged": source.read_bytes() == original, "copied_source_unchanged": copy.read_bytes() == original})
        raise


if __name__ == "__main__":
    main()
