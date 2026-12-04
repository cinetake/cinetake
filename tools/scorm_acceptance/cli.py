"""Owned generated SCORM Preview CLI acceptance; no build, browser, LMS or network."""
import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import struct
import sys
import xml.etree.ElementTree as ET
import zipfile


BOUND = 32 * 1024 * 1024
ASSETS = {
    "imsmanifest.xml", "index.html", "player.js", "player.css", "training.js",
    "training.css", "scorm12.js", "scorm-bootstrap.js", "video.mp4",
}
CP = "http://www.imsproject.org/xsd/imscp_rootv1p1p2"
ADL = "http://www.adlnet.org/xsd/adlcp_rootv1p2"
XSI = "http://www.w3.org/2001/XMLSchema-instance"
# Root control files packaged once approved files fill the application's slot.
CONTROLS = {"imscp_rootv1p1p2.xsd", "adlcp_rootv1p2.xsd", "ims_xml.xsd"}
SCHEMA_LOCATION = f"{CP} imscp_rootv1p1p2.xsd {ADL} adlcp_rootv1p2.xsd"
DOMAIN = b"ct-html SCORM 1.2 export fingerprint v1"


def load_shared(repo):
    # The read-only shared fixture helper must not create artifacts beside tools.
    sys.dont_write_bytecode = True
    path = repo / "tools" / "training_acceptance" / "cli.py"
    spec = importlib.util.spec_from_file_location("ct_training_cli_acceptance", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module, path


def check_extra(extra, require):
    cursor = 0
    while cursor < len(extra):
        require(cursor + 4 <= len(extra), "truncated ZIP extra field")
        tag, size = struct.unpack_from("<HH", extra, cursor)
        cursor += 4
        require(tag != 1, "ZIP64 extra field is not allowed")
        require(cursor + size <= len(extra), "truncated ZIP extra payload")
        cursor += size


def check_zip32(raw, entries, require):
    # This fixture has no comment. Read the actual classic EOCD rather than
    # searching compressed/content bytes for signatures that may occur by chance.
    require(len(raw) >= 22 and raw[-22:-18] == b"PK\x05\x06", "classic final ZIP EOCD")
    _, disk, directory_disk, on_disk, total, size, offset, comment = struct.unpack("<4s4H2IH", raw[-22:])
    require(disk == directory_disk == comment == 0 and on_disk == total == 9, "single-disk ZIP32 with nine entries")
    require(offset + size == len(raw) - 22, "no ZIP64 locator/end record between directory and EOCD")
    require(raw[offset:offset + 4] == b"PK\x01\x02", "central directory location")
    for entry in entries:
        require(entry.extract_version <= 20 and entry.volume == 0, "classic ZIP entry version/disk")
        require(entry.compress_type == zipfile.ZIP_STORED and entry.flag_bits & 9 == 0,
                "stored unencrypted entries without data descriptors")
        check_extra(entry.extra, require)
        position = entry.header_offset
        require(0 <= position and position + 30 <= offset, "local ZIP header bounds")
        header = struct.unpack_from("<4s5H3I2H", raw, position)
        signature, version, flags, method, _, _, crc, compressed, expanded, name_len, extra_len = header
        require(signature == b"PK\x03\x04" and version <= 20, "classic local ZIP header")
        require(flags == entry.flag_bits and method == entry.compress_type, "local/central flags and method")
        require((crc, compressed, expanded) == (entry.CRC, entry.compress_size, entry.file_size),
                "local/central CRC and lengths")
        data_start = position + 30 + name_len + extra_len
        require(data_start + compressed <= offset, "local entry data bounds")
        require(raw[position + 30:position + 30 + name_len] == entry.filename.encode("ascii"),
                "local/central fixed ASCII filename")
        check_extra(raw[position + 30 + name_len:data_start], require)


def check_manifest(raw, require, controls=False):
    require(b"<!DOCTYPE" not in raw.upper() and b"<!ENTITY" not in raw.upper(), "no XML DTD or entities")
    root = ET.fromstring(raw.decode("utf-8"))
    ns = lambda name: "{" + CP + "}" + name
    require(root.tag == ns("manifest"), "root SCORM manifest namespace")
    location = root.get("{" + XSI + "}schemaLocation")
    require(location == (SCHEMA_LOCATION if controls else None),
            "schema declarations match the packaged control files")
    require(root.findtext(ns("metadata") + "/" + ns("schema")) == "ADL SCORM"
            and root.findtext(ns("metadata") + "/" + ns("schemaversion")) == "1.2", "SCORM 1.2 metadata")
    collections = root.findall(ns("organizations"))
    require(len(collections) == 1, "one organization collection")
    organizations = collections[0].findall(ns("organization"))
    require(len(organizations) == 1 and collections[0].get("default") == organizations[0].get("identifier"),
            "one selected organization")
    items = list(organizations[0].iter(ns("item")))
    resources = root.findall(ns("resources") + "/" + ns("resource"))
    require(len(items) == len(resources) == 1, "one item and one resource")
    resource = resources[0]
    require(items[0].get("identifierref") == resource.get("identifier")
            and resource.get("type") == "webcontent"
            and resource.get("{" + ADL + "}scormtype") == "sco"
            and resource.get("href") == "index.html", "one SCO launches root index.html")
    files = [node.get("href") for node in resource.findall(ns("file"))]
    require(len(files) == 8 and set(files) == ASSETS - {"imsmanifest.xml"}, "manifest exact local payload inventory")
    require(all(node.tag == ns("file") for node in resource), "no resource dependencies or unlisted children")
    return {"organization": organizations[0].get("identifier"), "resource": resource.get("identifier"),
            "launch": resource.get("href"), "files": files}


def check_html(raw, video_raw, shared):
    require = shared.require
    doc = shared.Document(raw.decode("utf-8")).root
    nodes = list(doc.all())
    require(not any(node.tag == "img" for node in nodes), "authored image-like text became markup")
    scripts = [node.attrs.get("src") for node in nodes if node.tag == "script"]
    require(scripts == ["player.js", "training.js", "scorm12.js", "scorm-bootstrap.js"], "four ordered local scripts")
    for node in nodes:
        if "src" in node.attrs:
            require(node.attrs["src"] in ASSETS, "unexpected external/implicit HTML source")
        if "href" in node.attrs:
            require(node.attrs["href"] in ASSETS or node.attrs["href"].startswith("#"), "unexpected HTML link")
    training = doc.one(lambda node: node.attrs.get("id") == "training")
    require(training.attrs["data-pass-percent"] == "75", "literal pass threshold")
    template = doc.one(lambda node: node.attrs.get("id") == "training-data")
    articles = [node for node in template.all() if node.tag == "article"]
    require(len(articles) == 2, "two authored questions")
    for article, expected in zip(articles, shared.QUESTIONS):
        require(article.attrs["data-question-id"] == expected["id"], "stable question ID")
        require(float(article.attrs["data-question-time"]) == expected["time"], "literal question time")
        require(int(article.attrs["data-correct"]) == expected["correct"], "literal correct answer")
        for cls, text in [("question-prompt", expected["prompt"]), ("feedback-correct", expected["good"]),
                          ("feedback-incorrect", expected["bad"])]:
            require(article.one(lambda node: node.attrs.get("class") == cls).text() == text, "literal " + cls)
        choices = article.one(lambda node: node.attrs.get("class") == "question-choices")
        require([node.text() for node in choices.all() if node.tag == "li"] == expected["choices"], "literal choices")
    hotspot = doc.one(lambda node: "data-hotspot-id" in node.attrs)
    require(hotspot.attrs["data-hotspot-id"] == "3" and hotspot.text() == "Jump <literal>", "literal hotspot identity")
    for key, value in {"start": 1, "end": 5, "target": 6}.items():
        require(float(hotspot.attrs["data-hotspot-" + key]) == value, "literal hotspot " + key)
    require([float(hotspot.attrs["data-" + key]) for key in ["x", "y", "width", "height"]]
            == [0.25, 0.2, 0.3, 0.25], "literal hotspot rectangle")
    captions = [node for node in nodes if "data-caption-start" in node.attrs]
    require(len(captions) == 1 and captions[0].text() == "Caption <literal>", "literal soft caption")
    require(float(captions[0].attrs["data-caption-start"]) == 2
            and float(captions[0].attrs["data-caption-end"]) == 3, "literal caption clock")
    chapters = [node for node in nodes if "data-start" in node.attrs]
    require([(float(node.attrs["data-start"]), float(node.attrs["data-end"]), node.text()) for node in chapters]
            == [(1, 5, "Beginning"), (5, 8, "Later & <literal>")], "canonical chapter inventory")
    panel = doc.one(lambda node: node.attrs.get("id") == "scorm-panel")
    require(panel.attrs["data-range-start-ticks"] == "0"
            and panel.attrs["data-range-end-ticks"] == str(8 * shared.TICKS), "whole-range SCORM clocks")
    matches = list(re.finditer(
        rb'<section id="scorm-panel" aria-labelledby="scorm-heading" data-fingerprint="([0-9a-f]{64})"', raw))
    require(len(matches) == 1, "one exact generated fingerprint slot")
    slot = matches[0]
    advertised = slot.group(1).decode("ascii")
    require(panel.attrs["data-fingerprint"] == advertised and advertised != "0" * 64, "finalized fingerprint")
    # Do not rewrite the artifact, or replace other authored occurrences. Only
    # neutralize the independently located generated attribute in an in-memory copy.
    neutral = raw[:slot.start(1)] + b"0" * 64 + raw[slot.end(1):]
    digest = hashlib.sha256()
    for part in [DOMAIN, hashlib.sha256(video_raw).digest(), neutral]:
        digest.update(struct.pack("<Q", len(part)))
        digest.update(part)
    require(digest.hexdigest() == advertised, "independent video/HTML fingerprint")
    return advertised


def check_chapter_clock(raw, require):
    """Read the literal QuickTime and Nero clocks in this generated fixture."""
    def children(container, tag):
        at = 0
        result = []
        while at < len(container):
            require(len(container) - at >= 8, "bounded MP4 atom header")
            size, name = struct.unpack_from(">I4s", container, at)
            require(8 <= size <= len(container) - at, "bounded ordinary MP4 atom")
            if name == tag:
                result.append(container[at + 8:at + size])
            at += size
        return result

    def one(container, tag):
        found = children(container, tag)
        require(len(found) == 1, "one " + repr(tag))
        return found[0]

    movie = one(raw, b"moov")
    require(struct.unpack_from(">III", one(movie, b"mvhd"), 8)[1:] == (1000, 8000),
            "literal eight-second movie header")
    tracks = children(movie, b"trak")
    media = [one(track, b"mdia") for track in tracks]
    require(len(tracks) == 2, "video and chapter tracks")
    index = [i for i, part in enumerate(media) if one(part, b"hdlr")[8:12] == b"text"]
    require(len(index) == 1, "one QuickTime chapter text track")
    i = index[0]
    track, chapter = tracks[i], media[i]
    tkhd = one(track, b"tkhd")
    require(one(one(tracks[1 - i], b"tref"), b"chap") == tkhd[12:16]
            and struct.unpack_from(">I", tkhd, 20)[0] == 8000, "chapter reference and presentation end")
    require(struct.unpack_from(">II", one(chapter, b"mdhd"), 12) == (1000, 7000),
            "physical chapter media excludes the leading second")
    edits = one(one(track, b"edts"), b"elst")
    require(edits == struct.pack(">8I", 0, 2, 1000, 0xFFFFFFFF, 65536, 7000, 0, 65536),
            "empty lead plus full media maps chapter presentation to 1..8 seconds")
    samples = one(one(one(chapter, b"minf"), b"stbl"), b"stts")
    require(samples == struct.pack(">6I", 0, 2, 1, 4000, 1, 3000),
            "chapter samples span 1..5 and 5..8 seconds in presentation time")
    titles = [(10_000_000, b"Beginning"), (50_000_000, b"Later & <literal>")]
    expected = struct.pack(">IIB", 0x01000000, 0, len(titles))
    expected += b"".join(struct.pack(">QB", ticks, len(title)) + title for ticks, title in titles)
    require(one(one(movie, b"udta"), b"chpl") == expected, "literal Nero starts and titles")
    return {"presentation_ms": [[1000, 5000], [5000, 8000]], "media_duration_ms": 7000}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", type=Path, required=True)
    parser.add_argument("--project", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    parser.add_argument("--ffprobe", type=Path)
    parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[2])
    parser.add_argument("--timeout", type=int, default=120)
    parser.add_argument("--controls", action="store_true",
                        help="expect the three installed root control files and their manifest declaration")
    args = parser.parse_args()
    repo = args.repo.resolve(strict=True)
    shared, shared_path = load_shared(repo)
    require, sha, write_json, run_child = shared.require, shared.sha, shared.write_json, shared.run_child
    require(10 <= args.timeout <= 180, "timeout must be 10..180 seconds")
    source, cli = args.project.resolve(strict=True), args.cli.resolve(strict=True)
    original, _ = shared.check_fixture(source, repo)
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
    require(evidence.parent.resolve(strict=True).is_relative_to((repo / "target").resolve(strict=True)),
            "evidence must be inside the owned target tree")
    evidence.mkdir()
    state = evidence / "state"
    state.mkdir()
    env = os.environ.copy()
    for key in ["APPDATA", "LOCALAPPDATA", "TEMP", "TMP", "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME"]:
        directory = state / key.lower()
        directory.mkdir()
        env[key] = str(directory)
    copied_source = evidence / "generated.ctproj"
    copied_source.write_bytes(original)
    output = evidence / "scorm-cli.zip"
    arguments = ["export", copied_source, output, "--delivery", "scorm12", "--software", "--audio", "none",
                 "--resolution", "64x48", "--fps", "10", "--captions", "soft"]
    identities = {"cli": str(cli), "cli_sha256": sha(cli.read_bytes()), "source": str(source),
                  "source_sha256": sha(original), "ffprobe": str(ffprobe), "ffprobe_sha256": sha(ffprobe.read_bytes()),
                  "shared_helpers": str(shared_path), "shared_helpers_sha256": sha(shared_path.read_bytes()),
                  "runner_sha256": sha(Path(__file__).read_bytes())}
    write_json(evidence / "started.json", identities)
    try:
        require(run_child(cli, arguments, "export", evidence, state, args.timeout, env) == 0, "SCORM CLI export failed")
        require(output.stat().st_size <= BOUND, "generated ZIP exceeds 32 MiB")
        archive_bytes = output.read_bytes()
        extracted = evidence / "bundle"
        extracted.mkdir()
        payloads, assets = {}, {}
        with zipfile.ZipFile(output) as archive:
            entries = archive.infolist()
            expected = ASSETS | CONTROLS if args.controls else ASSETS
            require(len(entries) == len(expected) and set(archive.namelist()) == expected,
                    "exact unique SCORM assets")
            require(sum(entry.file_size for entry in entries) <= BOUND, "expanded package exceeds 32 MiB")
            check_zip32(archive_bytes, entries, require)
            for entry in entries:
                require(not entry.is_dir() and (entry.external_attr >> 16) & 0o170000 != 0o120000, "no directory/link payload")
                data = archive.read(entry)  # Standard CRC check; paths are fixed allowlisted leaves.
                require(bool(data), "empty payload")
                (extracted / entry.filename).write_bytes(data)
                payloads[entry.filename] = data
                assets[entry.filename] = {"bytes": len(data), "sha256": sha(data)}
        manifest = check_manifest(payloads["imsmanifest.xml"], require, args.controls)
        fingerprint = check_html(payloads["index.html"], payloads["video.mp4"], shared)
        probe_args = ["-v", "error", "-show_streams", "-show_chapters", "-show_format", "-of", "json", extracted / "video.mp4"]
        require(run_child(ffprobe, probe_args, "probe", evidence, state, 30, env) == 0, "ffprobe failed")
        probe = json.loads((evidence / "probe.stdout").read_text(encoding="utf-8"))
        videos = [stream for stream in probe["streams"] if stream["codec_type"] == "video"]
        require(len(videos) == 1 and len(probe["streams"]) == 2, "one video plus the existing MP4 chapter data track")
        data_streams = [stream for stream in probe["streams"] if stream["codec_type"] == "data"]
        require(len(data_streams) == 1 and data_streams[0]["codec_name"] == "bin_data"
                and data_streams[0]["codec_tag_string"] == "text"
                and int(data_streams[0]["nb_frames"]) == 2, "two chapter records, no audio or subtitle stream")
        require([(float(chapter["start_time"]), float(chapter["end_time"]), chapter["tags"]["title"])
                 for chapter in probe["chapters"]] == [(1, 5, "Beginning"), (5, 7, "Later & <literal>")],
                "exact ffprobe chapter starts and pinned reader's media-relative final end")
        require(float(probe["format"]["duration"]) == 8.0, "exact eight-second MP4 container duration")
        chapter_clock = check_chapter_clock(payloads["video.mp4"], require)
        video = videos[0]
        require(video["codec_name"] == "h264" and [video["width"], video["height"]] == [64, 48], "H264 64x48")
        require(video["avg_frame_rate"] == "10/1" and float(video["duration"]) == 8.0
                and int(video["nb_frames"]) == 80, "literal 10 fps / 8 s / 80 encoded frames")
        require(run_child(cli, arguments, "no-clobber", evidence, state, args.timeout, env) != 0, "existing ZIP was accepted")
        require(output.read_bytes() == archive_bytes, "existing ZIP bytes changed")
        require(source.read_bytes() == original and copied_source.read_bytes() == original, "source bytes changed")
        require(sha(cli.read_bytes()) == identities["cli_sha256"]
                and sha(ffprobe.read_bytes()) == identities["ffprobe_sha256"]
                and sha(shared_path.read_bytes()) == identities["shared_helpers_sha256"], "executable/helper identity changed")
        write_json(evidence / "passed.json", {"status": "passed", "zip_bytes": len(archive_bytes),
                   "zip_sha256": sha(archive_bytes), "assets": assets, "manifest": manifest,
                   "fingerprint": fingerprint, "source_sha256": sha(original), "whole_range_seconds": [0, 8],
                   "chapter_clock": chapter_clock, "ffprobe_final_chapter_end_seconds": 7,
                   "questions_seconds": [2, 4], "hotspot_seconds": [1, 5, 6], "captions_seconds": [2, 3],
                   "limits": "Actual whole-range CLI/ZIP32/manifest/metadata/probe/no-clobber only; no browser, LMS, XML-schema conformance, pixel, or selected-range CLI claim."})
        print("SCORM_CLI_EVIDENCE=" + str(evidence))
    except BaseException as error:
        write_json(evidence / "failed.json", {"type": type(error).__name__, "error": str(error),
                   "source_unchanged": source.read_bytes() == original,
                   "copied_source_unchanged": copied_source.read_bytes() == original})
        raise


if __name__ == "__main__":
    main()
