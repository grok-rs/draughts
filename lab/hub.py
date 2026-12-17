"""Shared storage of all sessions.

Files are written once and never changed, except `config.json` and
`code/bundle.tar.gz`. Everything the lab knows is derived from the list of
files, so a session can be killed at any moment without leaving anything to
repair.

`HfHub` keeps the files in a private Hugging Face dataset repository.
`DirHub` keeps them in a folder; the smoke test and the unit tests use it.
"""

import json
import os
import random
import shutil
import tempfile
import time
from pathlib import Path


# Seconds without any answer before a request counts as failed. Without a limit
# a connection that dies silently would hold a session, and its GPU, for hours.
REQUEST_LIMITS = {"connect": 30, "read": 120, "write": 120, "pool": 30}


def limited_client():
    """The library's own HTTP client, with time limits on requests that have none."""
    from huggingface_hub.utils._http import default_client_factory

    def limit(request):
        given = request.extensions.get("timeout") or {}
        request.extensions["timeout"] = {k: given.get(k) or v for k, v in REQUEST_LIMITS.items()}

    client = default_client_factory()
    client.event_hooks = {**client.event_hooks, "request": [*client.event_hooks["request"], limit]}
    return client


def open_hub(name, cache):
    """`name` is `user/repository`, or `dir:PATH`."""
    if name.startswith("dir:"):
        return DirHub(name[4:])
    return HfHub(name, cache)


class Hub:
    def files(self):
        """Sizes of all files by path."""
        raise NotImplementedError

    def read(self, path):
        """Current content, or None."""
        raise NotImplementedError

    def fetch(self, path):
        """Local copy of a file that never changes."""
        raise NotImplementedError

    def put(self, files, message):
        """Writes `{path: bytes or local Path}` in one step."""
        raise NotImplementedError

    def create(self, path, content, message, extra=None):
        """Writes `path` unless it exists; True if it now holds `content`.

        Of several sessions that create the same path at once, one succeeds.
        `extra` files are written in the same step.
        """
        raise NotImplementedError

    def json(self, path):
        content = self.read(path)
        return None if content is None else json.loads(content)

    def fixed_json(self, path):
        return json.loads(Path(self.fetch(path)).read_bytes())


class DirHub(Hub):
    def __init__(self, root):
        self.root = Path(root)
        self.root.mkdir(parents=True, exist_ok=True)

    def files(self):
        found = (p for p in self.root.rglob("*") if p.is_file() and not p.name.startswith(".tmp"))
        return {str(p.relative_to(self.root)): p.stat().st_size for p in found}

    def read(self, path):
        p = self.root / path
        return p.read_bytes() if p.is_file() else None

    def fetch(self, path):
        p = self.root / path
        if not p.is_file():
            raise FileNotFoundError(path)
        return p

    def _temporary(self, path, content):
        target = self.root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        handle, name = tempfile.mkstemp(prefix=".tmp", dir=target.parent)
        with os.fdopen(handle, "wb") as f:
            if isinstance(content, bytes):
                f.write(content)
            else:
                with open(content, "rb") as source:
                    shutil.copyfileobj(source, f)
        return name, target

    def put(self, files, message):
        for path, content in files.items():
            name, target = self._temporary(path, content)
            os.replace(name, target)

    def create(self, path, content, message, extra=None):
        name, target = self._temporary(path, content)
        try:
            os.link(name, target)  # fails if the target exists
        except FileExistsError:
            return target.read_bytes() == content
        finally:
            os.unlink(name)
        self.put(extra or {}, message)
        return True


class HfHub(Hub):
    def __init__(self, repo, cache):
        import huggingface_hub

        huggingface_hub.set_client_factory(limited_client)
        self.api = huggingface_hub.HfApi()
        self.repo = {"repo_id": repo, "repo_type": "dataset"}
        self.cache = Path(cache)
        self.local = {}

    def _retry(self, action, *moved):
        """Repeats `action` while the service or the network has trouble.

        A response status in `moved` is returned as None instead.
        """
        # HTTPError is the base class of whatever HTTP package the library uses.
        from huggingface_hub.errors import HfHubHTTPError, HTTPError, LocalEntryNotFoundError

        for attempt in range(8):
            try:
                return action()
            except HfHubHTTPError as e:
                status = e.response.status_code if e.response is not None else 500
                if status in moved:
                    return None
                # 409 and 412: another session committed at the same time.
                if status not in (409, 412, 429) and status < 500:
                    raise
                problem = f"status {status}"
            except LocalEntryNotFoundError as e:
                # A download whose request failed, for a reason told by the cause.
                response = getattr(e.__cause__, "response", None)
                status = response.status_code if response is not None else 500
                if status != 429 and status < 500:
                    raise
                problem = f"no answer, status {status}"
            except (HTTPError, ConnectionError, TimeoutError) as e:
                problem = type(e).__name__
            wait = min(300, 5 * 2**attempt) * random.uniform(0.7, 1.3)
            print(f"hub: {problem}, trying again in {wait:.0f} s", flush=True)
            time.sleep(wait)
        return action()

    def files(self):
        from huggingface_hub.hf_api import RepoFile

        def action():
            tree = self.api.list_repo_tree(recursive=True, **self.repo)
            return {f.path: f.size for f in tree if isinstance(f, RepoFile)}

        return self._retry(action)

    def read(self, path):
        # Not EntryNotFoundError: that also covers a service that did not answer.
        from huggingface_hub.errors import RemoteEntryNotFoundError

        def action():
            try:
                return Path(self.api.hf_hub_download(filename=path, cache_dir=self.cache, **self.repo)).read_bytes()
            except RemoteEntryNotFoundError:
                return None

        return self._retry(action)

    def fetch(self, path):
        if path not in self.local:
            self.local[path] = Path(
                self._retry(lambda: self.api.hf_hub_download(filename=path, cache_dir=self.cache, **self.repo))
            )
        return self.local[path]

    @staticmethod
    def _operations(files):
        from huggingface_hub import CommitOperationAdd

        # A fresh list per commit: the operations remember their upload.
        return [
            CommitOperationAdd(path_in_repo=p, path_or_fileobj=c if isinstance(c, bytes) else str(c))
            for p, c in files.items()
        ]

    def put(self, files, message):
        self._retry(
            lambda: self.api.create_commit(operations=self._operations(files), commit_message=message, **self.repo)
        )

    def create(self, path, content, message, extra=None):
        files = {path: content, **(extra or {})}
        for _ in range(20):
            head = self._retry(lambda: self.api.repo_info(**self.repo)).sha
            if self._retry(lambda: self.api.file_exists(filename=path, revision=head, **self.repo)):
                # It may be ours, if the answer to our commit got lost.
                return self.read(path) == content
            # Fails with 409 or 412 if anything was committed since `head`.
            done = self._retry(
                lambda: self.api.create_commit(
                    operations=self._operations(files), commit_message=message, parent_commit=head, **self.repo
                )
                or True,
                409,
                412,
            )
            if done:
                return True
            time.sleep(random.uniform(1, 5))
        raise RuntimeError(f"hub is too busy to create {path}")
