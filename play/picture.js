// A picture of a board that is pasted into a page. Claude reads it, behind play.py: see diagram.py.

// A bigger picture costs more. A smaller one costs mistakes: at 840 a piece was missed in a scan from a book.
const LONG_SIDE = 1120;

// A table or a text that is copied from an office program comes with a picture of itself. A game or a position in it is better than its picture.
function pictureIn(data) {
  const text = data.getData("text");
  try { if (text.trim() && readText(text)[0].read()) return; } catch {}
  return [...data.files].find(file => file.type.startsWith("image/"));
}

// The address of the picture as a JPEG, also of a small one, which Claude reads better enlarged.
async function pictureUrl(file) {
  const image = await createImageBitmap(file).catch(() => { throw fault(() => T("This picture cannot be opened. Copy it again, or take a screenshot of it.")); });
  const scale = LONG_SIDE / Math.max(image.width, image.height), canvas = document.createElement("canvas"), pen = canvas.getContext("2d");
  canvas.width = Math.round(image.width * scale); canvas.height = Math.round(image.height * scale);
  pen.fillStyle = "#fff"; pen.fillRect(0, 0, canvas.width, canvas.height);  // a JPEG shows black where a picture is transparent
  pen.imageSmoothingQuality = "high"; pen.drawImage(image, 0, 0, canvas.width, canvas.height);
  return canvas.toDataURL("image/jpeg", .95);
}

// The position and the squares that are to be checked.
const readPicture = (url, signal) => ask("/picture", {picture: url.split(",")[1]}, signal);
