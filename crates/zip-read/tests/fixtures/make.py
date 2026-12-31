"""Makes streamed.zip: a ZIP written to a place that cannot go back, such as a network connection."""
import pathlib
import zipfile


class Forward:
    def __init__(self, file):
        self.file = file

    def write(self, data):
        return self.file.write(data)

    def flush(self):
        self.file.flush()


with open(pathlib.Path(__file__).with_name("streamed.zip"), "wb") as file:
    with zipfile.ZipFile(Forward(file), "w", zipfile.ZIP_DEFLATED) as archive:
        info = zipfile.ZipInfo("notes/चित्र.txt", (2025, 2, 12, 9, 30, 0))
        info.compress_type = zipfile.ZIP_DEFLATED
        archive.writestr(info, "streamed text")
