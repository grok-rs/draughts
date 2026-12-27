// For build.py --stand-ins: an opening book with the positions of the real one, and in each every legal move.
import {readFileSync, writeFileSync} from "node:fs";
import {fileURLToPath} from "node:url";
process.chdir(fileURLToPath(new URL("./target/site/", import.meta.url)));
const {game} = await import("./target/site/api/game.mjs");  // build.py has left it an empty book
const start = "W:Wa1,c1,e1,g1,b2,d2,f2,h2,a3,c3,e3,g3:Bb6,d6,f6,h6,a7,c7,e7,g7,b8,d8,f8,h8";
const positions = [start, ...JSON.parse(readFileSync("public/openings.json", "utf8")).map(([, , fen]) => fen)];
writeFileSync("private/book.json", JSON.stringify(Object.fromEntries(positions.map(fen => [fen, game("state", {fen, moves: []}).moves]))));
