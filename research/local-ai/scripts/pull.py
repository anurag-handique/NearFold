# Downloads models from Docker's public catalogue and checks every SHA-256.
# usage: LAB=/some/folder python3 pull.py ai/qwen3.5:2b-q4_K_M ...     (cloud machine only, see README)
import hashlib, json, os, sys, urllib.request

LAB = os.environ["LAB"]
ACCEPT = ("application/vnd.oci.image.manifest.v1+json, application/vnd.oci.image.index.v1+json, "
          "application/vnd.docker.distribution.manifest.v2+json")


def get(url, headers={}):
    return urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=60)


def auth(repo):
    url = f"https://auth.docker.io/token?service=registry.docker.io&scope=repository:{repo}:pull"
    return {"Authorization": "Bearer " + json.load(get(url))["token"], "Accept": ACCEPT}


for ref in sys.argv[1:]:
    repo, tag = ref.split(":")
    base = f"https://registry-1.docker.io/v2/{repo}"
    manifest = json.load(get(f"{base}/manifests/{tag}", auth(repo)))
    folder = f"{LAB}/models/" + ref.replace("ai/", "").replace(":", "_")
    for i, layer in enumerate(manifest["layers"]):
        name = layer.get("annotations", {}).get("org.cncf.model.filepath")
        name = (name or ("model.gguf" if "gguf" in layer["mediaType"] else f"LICENSE{i}")).replace("..", "")
        if "mmproj" in name or "mmproj" in layer["mediaType"]:
            continue  # picture input, not needed
        path = f"{folder}/{name}"
        os.makedirs(os.path.dirname(path), exist_ok=True)
        digest = hashlib.sha256()
        with open(path, "wb") as out, get(f"{base}/blobs/{layer['digest']}", auth(repo)) as src:
            while block := src.read(1 << 22):
                out.write(block)
                digest.update(block)
        if "sha256:" + digest.hexdigest() != layer["digest"]:
            os.remove(path)
            raise SystemExit(f"checksum mismatch: {path}")
        print("ok", path, layer["size"], layer["digest"], flush=True)
