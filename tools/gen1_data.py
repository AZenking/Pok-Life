"""First-generation species data for PokéLife packs: names, personality and evolution rules.

Traits are 0–100 tendencies (activity, sociability, appetite). Level evolutions become growth
rules with experience 3×level and bond = level (max 60). Trade evolutions become bond
evolutions. Stone evolutions use the evolution-stone items from data/content.json.
Eevee (133) is built in and its stone forms stay with the existing item rules.
"""

# number, id, Chinese name, activity, sociability, appetite
SPECIES = [
    (1, "bulbasaur", "妙蛙种子", 45, 65, 55), (2, "ivysaur", "妙蛙草", 45, 60, 60),
    (3, "venusaur", "妙蛙花", 30, 55, 70), (4, "charmander", "小火龙", 70, 55, 55),
    (5, "charmeleon", "火恐龙", 75, 40, 60), (6, "charizard", "喷火龙", 80, 45, 65),
    (7, "squirtle", "杰尼龟", 60, 70, 50), (8, "wartortle", "卡咪龟", 60, 60, 55),
    (9, "blastoise", "水箭龟", 45, 55, 65), (10, "caterpie", "绿毛虫", 30, 55, 80),
    (11, "metapod", "铁甲蛹", 5, 40, 30), (12, "butterfree", "巴大蝶", 70, 65, 45),
    (13, "weedle", "独角虫", 35, 35, 75), (14, "kakuna", "铁壳蛹", 5, 30, 30),
    (15, "beedrill", "大针蜂", 85, 25, 50), (16, "pidgey", "波波", 65, 55, 45),
    (17, "pidgeotto", "比比鸟", 75, 50, 50), (18, "pidgeot", "大比鸟", 80, 50, 50),
    (19, "rattata", "小拉达", 85, 45, 75), (20, "raticate", "拉达", 70, 35, 85),
    (21, "spearow", "烈雀", 80, 25, 50), (22, "fearow", "大嘴雀", 80, 30, 55),
    (23, "ekans", "阿柏蛇", 55, 30, 65), (24, "arbok", "阿柏怪", 45, 25, 70),
    (25, "pikachu", "皮卡丘", 80, 70, 55), (26, "raichu", "雷丘", 70, 60, 60),
    (27, "sandshrew", "穿山鼠", 50, 40, 50), (28, "sandslash", "穿山王", 55, 35, 55),
    (29, "nidoran_f", "尼多兰", 50, 60, 50), (30, "nidorina", "尼多娜", 45, 65, 55),
    (31, "nidoqueen", "尼多后", 40, 70, 65), (32, "nidoran_m", "尼多朗", 60, 50, 55),
    (33, "nidorino", "尼多力诺", 65, 45, 60), (34, "nidoking", "尼多王", 60, 40, 70),
    (35, "clefairy", "皮皮", 55, 85, 55), (36, "clefable", "皮可西", 40, 80, 55),
    (37, "vulpix", "六尾", 55, 50, 45), (38, "ninetales", "九尾", 45, 40, 45),
    (39, "jigglypuff", "胖丁", 60, 80, 50), (40, "wigglytuff", "胖可丁", 50, 75, 55),
    (41, "zubat", "超音蝠", 75, 35, 55), (42, "golbat", "大嘴蝠", 70, 35, 70),
    (43, "oddish", "走路草", 45, 55, 50), (44, "gloom", "臭臭花", 35, 40, 55),
    (45, "vileplume", "霸王花", 30, 45, 55), (46, "paras", "派拉斯", 40, 45, 65),
    (47, "parasect", "派拉斯特", 25, 30, 70), (48, "venonat", "毛球", 45, 50, 60),
    (49, "venomoth", "摩鲁蛾", 65, 45, 50), (50, "diglett", "地鼠", 70, 40, 50),
    (51, "dugtrio", "三地鼠", 80, 45, 55), (52, "meowth", "喵喵", 70, 45, 65),
    (53, "persian", "猫老大", 55, 25, 55), (54, "psyduck", "可达鸭", 35, 60, 55),
    (55, "golduck", "哥达鸭", 65, 50, 55), (56, "mankey", "猴怪", 90, 20, 55),
    (57, "primeape", "火暴猴", 95, 15, 60), (58, "growlithe", "卡蒂狗", 75, 85, 60),
    (59, "arcanine", "风速狗", 85, 75, 65), (60, "poliwag", "蚊香蝌蚪", 70, 60, 50),
    (61, "poliwhirl", "蚊香君", 60, 55, 55), (62, "poliwrath", "蚊香泳士", 70, 50, 65),
    (63, "abra", "凯西", 10, 40, 30), (64, "kadabra", "勇基拉", 35, 35, 40),
    (65, "alakazam", "胡地", 30, 40, 35), (66, "machop", "腕力", 80, 60, 70),
    (67, "machoke", "豪力", 80, 55, 80), (68, "machamp", "怪力", 85, 50, 90),
    (69, "bellsprout", "喇叭芽", 60, 50, 75), (70, "weepinbell", "口呆花", 40, 40, 85),
    (71, "victreebel", "大食花", 35, 35, 90), (72, "tentacool", "玛瑙水母", 55, 30, 50),
    (73, "tentacruel", "毒刺水母", 50, 25, 60), (74, "geodude", "小拳石", 45, 45, 50),
    (75, "graveler", "隆隆石", 40, 40, 60), (76, "golem", "隆隆岩", 25, 40, 70),
    (77, "ponyta", "小火马", 85, 50, 50), (78, "rapidash", "烈焰马", 95, 45, 55),
    (79, "slowpoke", "呆呆兽", 5, 60, 70), (80, "slowbro", "呆壳兽", 10, 55, 70),
    (81, "magnemite", "小磁怪", 40, 35, 20), (82, "magneton", "三合一磁怪", 40, 35, 25),
    (83, "farfetchd", "大葱鸭", 60, 50, 50), (84, "doduo", "嘟嘟", 80, 55, 55),
    (85, "dodrio", "嘟嘟利", 80, 35, 60), (86, "seel", "小海狮", 60, 75, 60),
    (87, "dewgong", "白海狮", 50, 70, 55), (88, "grimer", "臭泥", 25, 45, 90),
    (89, "muk", "臭臭泥", 20, 45, 95), (90, "shellder", "大舌贝", 35, 40, 45),
    (91, "cloyster", "刺甲贝", 20, 25, 50), (92, "gastly", "鬼斯", 70, 50, 30),
    (93, "haunter", "鬼斯通", 75, 55, 35), (94, "gengar", "耿鬼", 70, 60, 40),
    (95, "onix", "大岩蛇", 40, 30, 60), (96, "drowzee", "催眠貘", 30, 40, 70),
    (97, "hypno", "引梦貘人", 30, 35, 60), (98, "krabby", "大钳蟹", 55, 40, 55),
    (99, "kingler", "巨钳蟹", 45, 35, 60), (100, "voltorb", "霹雳电球", 75, 30, 20),
    (101, "electrode", "顽皮雷弹", 85, 25, 20), (102, "exeggcute", "蛋蛋", 40, 55, 50),
    (103, "exeggutor", "椰蛋树", 25, 55, 60), (104, "cubone", "卡拉卡拉", 40, 25, 45),
    (105, "marowak", "嘎啦嘎啦", 50, 30, 50), (106, "hitmonlee", "飞腿郎", 85, 35, 60),
    (107, "hitmonchan", "快拳郎", 80, 40, 60), (108, "lickitung", "大舌头", 40, 65, 95),
    (109, "koffing", "瓦斯弹", 45, 30, 50), (110, "weezing", "双弹瓦斯", 40, 30, 55),
    (111, "rhyhorn", "独角犀牛", 60, 20, 65), (112, "rhydon", "钻角犀兽", 55, 25, 70),
    (113, "chansey", "吉利蛋", 45, 95, 50), (114, "tangela", "蔓藤怪", 45, 45, 60),
    (115, "kangaskhan", "袋兽", 50, 80, 70), (116, "horsea", "墨海马", 55, 40, 45),
    (117, "seadra", "海刺龙", 60, 25, 50), (118, "goldeen", "角金鱼", 65, 45, 45),
    (119, "seaking", "金鱼王", 60, 40, 50), (120, "staryu", "海星星", 60, 35, 35),
    (121, "starmie", "宝石海星", 70, 35, 35), (122, "mr_mime", "魔墙人偶", 60, 55, 45),
    (123, "scyther", "飞天螳螂", 90, 20, 55), (124, "jynx", "迷唇姐", 55, 60, 50),
    (125, "electabuzz", "电击兽", 85, 35, 60), (126, "magmar", "鸭嘴火兽", 75, 30, 65),
    (127, "pinsir", "凯罗斯", 70, 20, 60), (128, "tauros", "肯泰罗", 90, 25, 65),
    (129, "magikarp", "鲤鱼王", 90, 40, 40), (130, "gyarados", "暴鲤龙", 75, 15, 75),
    (131, "lapras", "拉普拉斯", 40, 90, 55), (132, "ditto", "百变怪", 50, 60, 50),
    (133, "eevee", "伊布", 55, 60, 50), (134, "vaporeon", "水伊布", 45, 50, 55),
    (135, "jolteon", "雷伊布", 75, 45, 50), (136, "flareon", "火伊布", 55, 65, 55),
    (137, "porygon", "多边兽", 50, 40, 30), (138, "omanyte", "菊石兽", 35, 45, 50),
    (139, "omastar", "多刺菊石兽", 30, 35, 60), (140, "kabuto", "化石盔", 40, 40, 50),
    (141, "kabutops", "镰刀盔", 70, 25, 60), (142, "aerodactyl", "化石翼龙", 90, 20, 70),
    (143, "snorlax", "卡比兽", 5, 60, 100), (144, "articuno", "急冻鸟", 50, 20, 40),
    (145, "zapdos", "闪电鸟", 80, 20, 50), (146, "moltres", "火焰鸟", 65, 20, 50),
    (147, "dratini", "迷你龙", 50, 60, 50), (148, "dragonair", "哈克龙", 50, 60, 55),
    (149, "dragonite", "快龙", 60, 85, 70), (150, "mewtwo", "超梦", 50, 5, 40),
    (151, "mew", "梦幻", 85, 70, 45),
]

# from, to, level
LEVEL = [
    (1, 2, 16), (2, 3, 32), (4, 5, 16), (5, 6, 36), (7, 8, 16), (8, 9, 36), (10, 11, 7),
    (11, 12, 10), (13, 14, 7), (14, 15, 10), (16, 17, 18), (17, 18, 36), (19, 20, 20),
    (21, 22, 20), (23, 24, 22), (27, 28, 22), (29, 30, 16), (32, 33, 16), (41, 42, 22),
    (43, 44, 21), (46, 47, 24), (48, 49, 31), (50, 51, 26), (52, 53, 28), (54, 55, 33),
    (56, 57, 28), (60, 61, 25), (63, 64, 16), (66, 67, 28), (69, 70, 21), (72, 73, 30),
    (74, 75, 25), (77, 78, 40), (79, 80, 37), (81, 82, 30), (84, 85, 31), (86, 87, 34),
    (88, 89, 38), (92, 93, 25), (96, 97, 26), (98, 99, 28), (100, 101, 30), (104, 105, 28),
    (109, 110, 35), (111, 112, 42), (116, 117, 32), (118, 119, 33), (129, 130, 20),
    (138, 139, 40), (140, 141, 40), (147, 148, 30), (148, 149, 55),
]
# Trade evolutions in the original games; here they need a close bond instead.
BOND = [(64, 65), (67, 68), (75, 76), (93, 94)]
# from, item, to
STONE = [
    (25, "thunder_stone", 26), (30, "moon_stone", 31), (33, "moon_stone", 34),
    (35, "moon_stone", 36), (37, "fire_stone", 38), (39, "moon_stone", 40),
    (44, "leaf_stone", 45), (58, "fire_stone", 59), (61, "water_stone", 62),
    (70, "leaf_stone", 71), (90, "water_stone", 91), (102, "leaf_stone", 103),
    (120, "water_stone", 121),
]
LEGENDARY = {144, 145, 146, 150, 151}
BUILT_IN = {133}


def species_table():
    """Returns {number: (id, species dict)} ready for a version-1 pack manifest."""
    ids = {n: key for n, key, *_ in SPECIES}
    table = {}
    for n, key, name, activity, sociability, appetite in SPECIES:
        entry = dict(dex=n, name=name, sprite=key, activity=activity,
                     sociability=sociability, appetite=appetite)
        if n in LEGENDARY:
            entry.update(rare=True, adoptable=False)
        table[n] = (key, entry)
    for a, b, level in LEVEL:
        table[a][1]["evolution"] = dict(into=ids[b], experience=3 * level, bond=min(60, level))
    for a, b in BOND:
        table[a][1]["evolution"] = dict(into=ids[b], experience=90, bond=60)
    for a, item, b in STONE:
        table[a][1].setdefault("stones", {})[item] = ids[b]
    return table


if __name__ == "__main__":
    table = species_table()
    assert len(table) == 151 and len({k for k, _ in table.values()}) == 151
    print(len(table), "species,", sum("evolution" in e for _, e in table.values()), "growth rules,",
          sum(len(e.get("stones", {})) for _, e in table.values()), "stone rules")
