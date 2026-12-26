"""Build Reminote's key-free recipe directory from publisher sitemap URLs."""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import json
import re
import sys
import urllib.error
import urllib.parse
import urllib.request
import urllib.robotparser
import xml.etree.ElementTree as ET

NS = "{http://www.sitemaps.org/schemas/sitemap/0.9}"
AGENT = "ReminoteRecipeIndex/1.0"
MAX_BYTES = 5_000_000
# origin, language, sitemap index, which child sitemaps hold recipes, what a recipe page path looks like, how many
# child sitemaps to read. Only sites whose robots.txt lets this agent in and whose pages carry schema.org Recipe data
# (the app reads that) belong here; the page itself is fetched through /api/fetch, so add new hosts to nginx.conf too.
SOURCES = (
    ("https://yemek.com", "tr", "/sitemaps/sitemap_index.xml", r"/sitemaps/recipe-sitemap\d+\.xml", r"/tarif/[^/]+/", 40),
    ("https://www.lezzet.com.tr", "tr", "/sitemap", r"/sitemap/tarif(\?p=\d+)?", r"/yemek-tarifleri/(?:[^/]+/){1,3}[^/]+", 40),
    ("https://www.bbcgoodfood.com", "en", "/sitemap.xml", r"/sitemaps/\d{4}-Q[1-4]-recipe\.xml", r"/recipes/[^/]+", 64),
)


def fetch(url):
    request = urllib.request.Request(url, headers={"User-Agent": AGENT, "Accept": "application/xml,text/plain"})
    with urllib.request.urlopen(request, timeout=12) as response:
        body = response.read(MAX_BYTES + 1)
    if len(body) > MAX_BYTES:
        raise ValueError("sitemap exceeds size limit")
    return body


def path_on(origin, value, query=False):
    try:
        parsed = urllib.parse.urlsplit(value.strip())
    except ValueError:
        return None
    if f"{parsed.scheme}://{parsed.netloc}" != origin or parsed.fragment or (parsed.query and not query):
        return None
    return parsed.path + (f"?{parsed.query}" if parsed.query else "")


def sitemap_children(origin, index, pattern, limit):
    doc = ET.fromstring(fetch(origin + index))
    paths = []
    for entry in doc.iter(f"{NS}loc"):
        path = path_on(origin, entry.text or "", query=True)
        if path and re.fullmatch(pattern, path):
            paths.append(path)
    return paths[:limit]


def build_source(source):
    origin, lang, index, pattern, recipe, limit = source
    robot = urllib.robotparser.RobotFileParser(origin + "/robots.txt")
    robot.parse(fetch(robot.url).decode("utf-8", "replace").splitlines())
    paths = sitemap_children(origin, index, pattern, limit)
    paths = [path for path in paths if robot.can_fetch(AGENT, origin + path)]

    def read(path):
        try:
            xml = ET.fromstring(fetch(origin + path))
        except (OSError, ET.ParseError, ValueError) as error:
            print(f"Skipped {origin + path}: {error}", file=sys.stderr)
            return []
        results = []
        for item in xml.iter(f"{NS}loc"):
            url = item.text or ""
            route = path_on(origin, url)
            if route and re.fullmatch(recipe, route) and robot.can_fetch(AGENT, url):
                results.append(route)
        return results

    with ThreadPoolExecutor(max_workers=4) as pool:
        recipes = list(dict.fromkeys(path for entries in pool.map(read, paths) for path in entries))
    print(f"{origin}: {len(recipes)} recipe URLs")
    return {"origin": origin, "language": lang, "paths": recipes}


def main():
    results = []
    for source in SOURCES:
        try:
            found = build_source(source)
            if found["paths"]:
                results.append(found)
        except (OSError, ET.ParseError, ValueError) as error:
            print(f"Skipped {source[0]}: {error}", file=sys.stderr)
    if not results:
        raise SystemExit("No recipe sources responded; existing index was kept.")
    # Written next to the site's other static files; pass another path to write elsewhere.
    target = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parents[1] / "web" / "public" / "recipe-index.json"
    temporary = target.with_suffix(".tmp")
    temporary.write_text(json.dumps(results, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    temporary.replace(target)


if __name__ == "__main__":
    main()
