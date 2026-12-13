"""Encode the PokéLife pixel mark as multi-resolution, 32-bit Windows icons."""

import struct
from pathlib import Path

INK = {
    "#": "162536",  # ink
    "r": "fc4a48",
    "s": "bf233f",
    "o": "ff8665",
    "w": "fffdf2",
    "b": "badce2",
    "c": "77adc2",
    "g": "2cb773",
    "l": "a1ed68",
    "t": "097664",
    "y": "ffcb54",
}

# Simplify the highlight, button and leaves for the notification area.
SMALL = (
    ".........#####..",
    "..#####.#lllg#..",
    "..#lllg#llggt#..",
    "...#gggtggtt#...",
    "....########....",
    "...##oorrrr##...",
    "..#owwrrrrrrs#..",
    ".#owwrrrrrrrss#.",
    ".#rrrr####rrss#.",
    ".#####wyyw#####.",
    ".#bww#wyyw#wwb#.",
    ".#bwww####wwbb#.",
    "..#bwwwwwwwbc#..",
    "...#bbwwwbbc#...",
    "....##cccc##....",
    "......####......",
)

LARGE = (
    "....................#######.....",
    "..................##llllll##....",
    ".................#llllggggg#....",
    "....#######.....#lllggggggt#....",
    "....#llllll##..#llggggggtt#.....",
    "....#llgggggg##lgggggggttt#.....",
    "....#ggggggggt#ggggggtttt#......",
    ".....#gggggggt#ggggtttt##.......",
    "......##ggtttt#ggttt###.........",
    "........##############..........",
    ".......##ooorrrrrrrrss##........",
    "......#ooooorrrrrrrrrrss#.......",
    ".....#oowwwrrrrrrrrrrrrss#......",
    "....#oowwwwrrrrrrrrrrrrrss#.....",
    "...#oowwwrrrrrrrrrrrrrrrsss#....",
    "...#oorrrrrrrrrrrrrrrrrrsss#....",
    "..#orrrrrrrrr#####rrrrrrrsss#...",
    "..#rrrrrrrrr#######rrrrrrsss#...",
    "..#rrrrrrrr##wwwww##rrrrrsss#...",
    "..##########wwyyyww##########...",
    "..##########wyyyyyw##########...",
    "..#bbwwwwww#wwyyyww#wwwwwwbb#...",
    "..#bbwwwwww##wwwww##wwwwwbbb#...",
    "...#bwwwwwww#######wwwwwbbb#....",
    "...#bbwwwwwww#####wwwwwbbbc#....",
    "....#bbwwwwwwwwwwwwwwwbbbc#.....",
    ".....#bbwwwwwwwwwwwwwbbbc#......",
    "......#bbbwwwwwwwwwbbbbc#.......",
    ".......##bbbbbbbbbbbbc##........",
    ".........##ccccccccc##..........",
    "...........#########............",
    "................................",
)


def dib(size):
    art = SMALL if size < 24 else LARGE
    assert all(len(row) == len(art) for row in art)
    pick = [(2 * i + 1) * len(art) // (2 * size) for i in range(size)]
    stride = (size + 31) // 32 * 4
    pixels = bytearray()
    mask = bytearray(size * stride)
    for y, row in enumerate(reversed(pick)):
        for x, col in enumerate(pick):
            color = art[row][col]
            if color == ".":
                mask[y * stride + x // 8] |= 128 >> (x % 8)
                pixels.extend(bytes(4))
            else:
                pixels.extend(bytes.fromhex(INK[color])[::-1] + b"\xff")
    header = struct.pack("<IiiHH6I", 40, size, 2 * size, 1, 32, 0, len(pixels), 0, 0, 0, 0)
    return header + pixels + mask


def main():
    sizes = (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)
    header = bytearray(struct.pack("<3H", 0, 1, len(sizes)))
    data = bytearray()
    for size in sizes:
        image = dib(size)
        offset = 6 + 16 * len(sizes) + len(data)
        header.extend(struct.pack("<4B2H2I", size % 256, size % 256, 0, 0, 1, 32, len(image), offset))
        data.extend(image)
    path = Path(__file__).resolve().parents[1] / "assets" / "pokelife.ico"
    path.parent.mkdir(exist_ok=True)
    path.write_bytes(header + data)


if __name__ == "__main__":
    main()
