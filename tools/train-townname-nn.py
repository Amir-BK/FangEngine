#!/usr/bin/env python3
# Offline trainer for FangEngine's deterministic fixed-point Slavic town-name MLP.
# Usage: python3 tools/train-townname-nn.py
# Trains a 4-char context MLP conditioned on (flavor: Russian/Czech, class: hamlet/village/town)
# on a curated embedded corpus of real Russian, Ukrainian, and Czech/Slovak settlement names
# encoded as Cyrillic letter IDs (0=BOS/EOS, 1=' ', 2='-', 3..34=A..YA). Quantizes weights to i8
# with Q10 integer scales and writes examples/worldgen/src/townname_weights.rs (pure ASCII).
import math
import os
import random
import sys

# Alphabet: 0=BOS/EOS, 1=' ', 2='-', 3..=34 = Cyrillic uppercase А..Я (without Ё, mapped to Е)
ALPHABET = [
    "", " ", "-",
    "А", "Б", "В", "Г", "Д", "Е", "Ж", "З", "И", "Й", "К", "Л", "М", "Н", "О", "П",
    "Р", "С", "Т", "У", "Ф", "Х", "Ц", "Ч", "Ш", "Щ", "Ъ", "Ы", "Ь", "Э", "Ю", "Я",
]
CHAR_TO_ID = {ch: i for i, ch in enumerate(ALPHABET) if i >= 1}
CHAR_TO_ID["Ё"] = CHAR_TO_ID["Е"]

VOCAB = len(ALPHABET)  # 35
CTX = 4
EMB = 8
COND = 4  # [is_czech, is_russian, is_hamlet, is_town]  (village: 0, 0)
IN_DIM = CTX * EMB + COND  # 36
HIDDEN = 48
OUT_DIM = VOCAB  # 35

# Scale constants (fixed-point Q10 = 1024)
Q_SCALE = 1024
EXP_SCALE = 4096

# Curated provincial/rural settlement names (famous capitals excluded).
# Tuple: (cyrillic_name, flavor: 0=Russian 1=Czech/Slovak, class: 0=hamlet 1=village 2=town)
CORPUS = [
    # --- Russian & Ukrainian rural hamlets (class=0) ---
    ("БЕРЕЗКА", 0, 0), ("СОСНОВКА", 0, 0), ("ДУБРОВКА", 0, 0), ("КАМЕНКА", 0, 0),
    ("МАЛИНОВКА", 0, 0), ("ОЛЬХОВКА", 0, 0), ("РЯБИНОВКА", 0, 0), ("КАЛИНОВКА", 0, 0),
    ("ЕЛОВКА", 0, 0), ("ЛИПОВКА", 0, 0), ("КЛЕНОВКА", 0, 0), ("КЕДРОВКА", 0, 0),
    ("ВИШНЕВКА", 0, 0), ("ЯБЛОНОВКА", 0, 0), ("ОСИНОВКА", 0, 0), ("ИВОВКА", 0, 0),
    ("ГОРКИ", 0, 0), ("КЛЮЧИ", 0, 0), ("ПЕСКИ", 0, 0), ("ТОПКИ", 0, 0),
    ("БУГРЫ", 0, 0), ("РУЧЬИ", 0, 0), ("БОРКИ", 0, 0), ("ЛУЖКИ", 0, 0),
    ("ПРУДКИ", 0, 0), ("КУСТЫ", 0, 0), ("ХОЛМЫ", 0, 0), ("ГРЯЗКИ", 0, 0),
    ("ПЕТРОВКА", 0, 0), ("ИВАНОВКА", 0, 0), ("КОЗЛОВКА", 0, 0), ("ОРЛОВКА", 0, 0),
    ("СОКОЛОВКА", 0, 0), ("ВОЛКОВКА", 0, 0), ("ЗАЙЦЕВКА", 0, 0), ("ВОРОНОВКА", 0, 0),
    ("БОРИСОВКА", 0, 0), ("СЕРГЕЕВКА", 0, 0), ("ФЕДОРОВКА", 0, 0), ("ТИХОНОВКА", 0, 0),
    ("ВАСИЛЬЕВКА", 0, 0), ("МИХАЙЛОВКА", 0, 0), ("МАКСИМОВКА", 0, 0), ("ПОКРОВКА", 0, 0),
    ("ГРИГОРЬЕВКА", 0, 0), ("НИКОЛАЕВКА", 0, 0), ("ЛЕБЕДЕВКА", 0, 0), ("ЖУРАВЛЕВКА", 0, 0),
    ("ВЕСЕЛОВКА", 0, 0), ("СВЕТЛОВКА", 0, 0), ("КРАСНОВКА", 0, 0), ("БЕЛОВКА", 0, 0),
    ("ГЛУБОВКА", 0, 0), ("МОХОВКА", 0, 0), ("СТЕПОВКА", 0, 0), ("ПАВЛОВКА", 0, 0),
    ("АНДРЕЕВКА", 0, 0), ("ДМИТРИЕВКА", 0, 0), ("РОМАНОВКА", 0, 0), ("СТЕПАНОВКА", 0, 0),
    ("ТАРАСОВКА", 0, 0), ("ДАНИЛОВКА", 0, 0), ("КИРИЛЛОВКА", 0, 0), ("МАРКОВКА", 0, 0),
    ("ГЛИНКА", 0, 0), ("ДУБКИ", 0, 0), ("РОЩА", 0, 0), ("ПОЛЯНКА", 0, 0),
    ("ЗАРЕЧКА", 0, 0), ("РЕЧКА", 0, 0), ("ДОЛИНКА", 0, 0), ("БАЛКА", 0, 0),
    ("ОСТРОВКИ", 0, 0), ("ВЫСЕЛКИ", 0, 0), ("ПОЧИНОК", 0, 0), ("ХУТОРОК", 0, 0),
    ("ЗАТОН", 0, 0), ("ПЛЕС", 0, 0), ("БРОД", 0, 0), ("МОСТИК", 0, 0),
    ("СЕЛИЩЕ", 0, 0), ("ГОРОДИЩЕ", 0, 0), ("ПРИГОРОК", 0, 0), ("ЗАБОРЬЕ", 0, 0),
    ("ПОЛЕВКА", 0, 0), ("ЛУГОВКА", 0, 0), ("ШИШКИ", 0, 0), ("ПЕНЬКИ", 0, 0),
    ("ОРЕШКИ", 0, 0), ("МАЛИНКИ", 0, 0), ("ГРИБКИ", 0, 0), ("ЯГОДНОЕ", 0, 0),
    ("ТИХВИНКА", 0, 0), ("БРУСНИКА", 0, 0), ("ЧЕРНИКА", 0, 0), ("ВЕРБОВКА", 0, 0),
    ("ТОПОЛЕВКА", 0, 0), ("СМЕЛОВКА", 0, 0), ("ДОБРОВКА", 0, 0), ("ЛЮБОВКА", 0, 0),

    # --- Russian & Ukrainian villages (class=1) ---
    ("БЕРЕЗИНО", 0, 1), ("ИВАНОВО", 0, 1), ("БОРИСОВО", 0, 1), ("ВОЛКОВО", 0, 1),
    ("МЕДВЕДЕВО", 0, 1), ("ЗАЙЦЕВО", 0, 1), ("ВОРОНОВО", 0, 1), ("КОРШУНОВО", 0, 1),
    ("ЯСТРЕБОВО", 0, 1), ("ГОЛУБЕВО", 0, 1), ("СОКОЛОВО", 0, 1), ("ОРЛОВО", 0, 1),
    ("КОЗЛОВО", 0, 1), ("ДУБОВО", 0, 1), ("БОРОВО", 0, 1), ("ОЛЬХОВО", 0, 1),
    ("ЯСЕНЕВО", 0, 1), ("КЛЕНОВО", 0, 1), ("ЛИПОВО", 0, 1), ("ОРЕХОВО", 0, 1),
    ("СОСНОВО", 0, 1), ("КАМЕНОВО", 0, 1), ("ПЕТРОВО", 0, 1), ("ПАВЛОВО", 0, 1),
    ("МИХАЙЛОВО", 0, 1), ("ТИМОФЕЕВО", 0, 1), ("ДЕНИСОВО", 0, 1), ("КАРПОВО", 0, 1),
    ("КУЗЬМИНО", 0, 1), ("ФОМИНО", 0, 1), ("МАРЬИНО", 0, 1), ("ЕЛЕНИНО", 0, 1),
    ("КАМЫШОВО", 0, 1), ("БОЛОТНОЕ", 0, 1), ("МОХОВОЕ", 0, 1), ("ЛУГОВОЕ", 0, 1),
    ("ПОЛЕВОЕ", 0, 1), ("СТЕПНОЕ", 0, 1), ("ЛЕСНОЕ", 0, 1), ("ОЗЕРНОЕ", 0, 1),
    ("РЕЧНОЕ", 0, 1), ("ГОРНОЕ", 0, 1), ("ДОЛИННОЕ", 0, 1), ("КРАСНОЕ", 0, 1),
    ("ЗЕЛЕНОЕ", 0, 1), ("ЧЕРНОЕ", 0, 1), ("БЕЛОЕ", 0, 1), ("СВЕТЛОЕ", 0, 1),
    ("ГЛУБОКОЕ", 0, 1), ("ТИХОЕ", 0, 1), ("ВЫСОКОЕ", 0, 1), ("ШИРОКОЕ", 0, 1),
    ("ДОЛГОЕ", 0, 1), ("КРУГЛОЕ", 0, 1), ("СУХОЕ", 0, 1), ("ВИШНЕВОЕ", 0, 1),
    ("РЯБИНОВО", 0, 1), ("МАЛИНОВО", 0, 1), ("ТОПОЛЕВО", 0, 1), ("ВЕРБОВО", 0, 1),
    ("ЗАРЕЧЬЕ", 0, 1), ("ЗАЛЕСЬЕ", 0, 1), ("ЗАОЗЕРЬЕ", 0, 1), ("ЗАБОЛОТЬЕ", 0, 1),
    ("ПРИГОРЬЕ", 0, 1), ("ПОДГОРЬЕ", 0, 1), ("МЕЖГОРЬЕ", 0, 1), ("ПОРЕЧЬЕ", 0, 1),
    ("НОВОСЕЛКИ", 0, 1), ("СТАРИЦА", 0, 1), ("ДУБРАВА", 0, 1), ("ПОЛЯНА", 0, 1),
    ("БЕРЕСНЕВО", 0, 1), ("КАРАЧЕВО", 0, 1), ("КРИВИНО", 0, 1), ("СЕЛИНО", 0, 1),
    ("ТУЛИНО", 0, 1), ("ВЕРЕЙНО", 0, 1), ("САВИНО", 0, 1), ("РОДИНО", 0, 1),
    ("ТИТОВО", 0, 1), ("ЛУКИНО", 0, 1), ("ЧЕРНОВО", 0, 1), ("СЕВЕРНОЕ", 0, 1),
    ("ЮЖНОЕ", 0, 1), ("ВОСТОЧНОЕ", 0, 1), ("ЗАПАДНОЕ", 0, 1), ("МИРНОЕ", 0, 1),
    ("ВОЛЬНОЕ", 0, 1), ("РОДНОЕ", 0, 1), ("ДАЛЬНЕЕ", 0, 1), ("НИЖНЕЕ", 0, 1),
    ("ВЕРХНЕЕ", 0, 1), ("СРЕДНЕЕ", 0, 1), ("НОВОЕ", 0, 1), ("СТАРОЕ", 0, 1),
    ("ПОКРОВ", 0, 1), ("НИКОЛЬСКОЕ", 0, 1), ("СПАССКОЕ", 0, 1), ("ТРОИЦКОЕ", 0, 1),
    ("ИЛЬИНСКОЕ", 0, 1), ("РОЖДЕСТВЕНО", 0, 1), ("УСПЕНСКОЕ", 0, 1), ("ЗНАМЕНКА", 0, 1),
    ("РАМЕНЬЕ", 0, 1), ("КОЛОСОВО", 0, 1), ("ЗЕРНОВО", 0, 1), ("НИВОВО", 0, 1),

    # --- Russian & Ukrainian towns (class=2) ---
    ("БОРОВСК", 0, 2), ("ПОДОЛЬСК", 0, 2), ("КОЗЕЛЬСК", 0, 2), ("РЫЛЬСК", 0, 2),
    ("СЕВСК", 0, 2), ("ТРУБЧЕВСК", 0, 2), ("СМОЛЕНСК", 0, 2), ("БРЯНСК", 0, 2),
    ("КУРСК", 0, 2), ("ЛИПЕЦК", 0, 2), ("САРАНСК", 0, 2), ("ОБНИНСК", 0, 2),
    ("ТРОИЦК", 0, 2), ("ШАЦК", 0, 2), ("КЛИН", 0, 2), ("ТВЕРЬ", 0, 2),
    ("КАЛУГА", 0, 2), ("ТУЛА", 0, 2), ("РЯЗАНЬ", 0, 2), ("ТАМБОВ", 0, 2),
    ("ПЕНЗА", 0, 2), ("РОСТОВ", 0, 2), ("СУЗДАЛЬ", 0, 2), ("МУРОМ", 0, 2),
    ("КОСТРОМА", 0, 2), ("ВОЛОГДА", 0, 2), ("ПСКОВ", 0, 2), ("ВЯЗЬМА", 0, 2),
    ("РЖЕВ", 0, 2), ("ТОРЖОК", 0, 2), ("УГЛИЧ", 0, 2), ("МЫШКИН", 0, 2),
    ("КИНЕШМА", 0, 2), ("ШУЯ", 0, 2), ("ЕЛЕЦ", 0, 2), ("БЕЛЕВ", 0, 2),
    ("ТАРУСА", 0, 2), ("ОБОЯНЬ", 0, 2), ("ЛЬГОВ", 0, 2), ("СУДЖА", 0, 2),
    ("СТАРОДУБ", 0, 2), ("ПОЧЕП", 0, 2), ("МГЛИН", 0, 2), ("КЛИНЦЫ", 0, 2),
    ("ЗВЕНИГОРОД", 0, 2), ("БЕЛГОРОД", 0, 2), ("НОВГОРОД", 0, 2), ("КАЛИНИН", 0, 2),
    ("ВОРОНЕЖ", 0, 2), ("САРАТОВ", 0, 2), ("ЯРОСЛАВЛЬ", 0, 2), ("ВЛАДИМИР", 0, 2),
    ("ИВАНОВО", 0, 2), ("ОРЕЛ", 0, 2), ("ДОРОГОБУЖ", 0, 2), ("ГАГАРИН", 0, 2),
    ("МОЖАЙСК", 0, 2), ("ВОЛОКОЛАМСК", 0, 2), ("ДМИТРОВ", 0, 2), ("СЕРПУХОВ", 0, 2),
    ("КОЛОМНА", 0, 2), ("ЗАРАЙСК", 0, 2), ("КАШИРА", 0, 2), ("ОЗЕРСК", 0, 2),
    ("КАМЕНСК", 0, 2), ("ЧЕРНОГОРСК", 0, 2), ("ЗЕЛЕНОГОРСК", 0, 2), ("БЕЛОГОРСК", 0, 2),
    ("КРАСНОГОРСК", 0, 2), ("ВОЛЖСК", 0, 2), ("КОТОВСК", 0, 2), ("БОЛОТСК", 0, 2),
    ("ЗЕЛЕНОДОЛЬСК", 0, 2), ("НОВОЗЫБКОВ", 0, 2), ("ЧЕХОВ", 0, 2), ("КОНАКОВО", 0, 2),
    ("КИМРЫ", 0, 2), ("КАЛЯЗИН", 0, 2), ("БЕЖЕЦК", 0, 2), ("ОСТАШКОВ", 0, 2),
    ("НЕЛИДОВО", 0, 2), ("ТОРОПЕЦ", 0, 2), ("ХОЛМ", 0, 2), ("ВАЛДАЙ", 0, 2),
    ("БОРОВИЧИ", 0, 2), ("ТИХВИН", 0, 2), ("ЛУГА", 0, 2), ("ВЫБОРГ", 0, 2),
    ("ВЕЛИЖ", 0, 2), ("ПОЧИНОК", 0, 2), ("РОСЛАВЛЬ", 0, 2), ("САФОНОВО", 0, 2),
    ("ЯРЦЕВО", 0, 2), ("ДУХОВЩИНА", 0, 2), ("КРАСНОДАР", 0, 2), ("ЛУГАНСК", 0, 2),

    # --- Czech / Slovak transliterated to Cyrillic: hamlets (class=0) ---
    ("БОРОВКА", 1, 0), ("БРЕЗКА", 1, 0), ("БЛАТКА", 1, 0), ("ДОЛКА", 1, 0),
    ("ГОРКА", 1, 0), ("КРАСНА", 1, 0), ("ЛИПКА", 1, 0), ("ЛУЧКА", 1, 0),
    ("МАЛА", 1, 0), ("МОКРА", 1, 0), ("НОВКА", 1, 0), ("ОСТРКА", 1, 0),
    ("ПЕСКА", 1, 0), ("ПОЛКА", 1, 0), ("РАККА", 1, 0), ("СКАЛКА", 1, 0),
    ("СЛАВКА", 1, 0), ("СТРЖА", 1, 0), ("ТИХА", 1, 0), ("ВРБКА", 1, 0),
    ("ДОБРИК", 1, 0), ("ДУБИК", 1, 0), ("ГРИБИК", 1, 0), ("КАМИК", 1, 0),
    ("КРАЛИК", 1, 0), ("ЛЕСИК", 1, 0), ("ЛУЖИК", 1, 0), ("МИЛИК", 1, 0),
    ("РАДНИК", 1, 0), ("РУДНИК", 1, 0), ("СЕДЛИК", 1, 0), ("СЛАВИК", 1, 0),
    ("СТАРИК", 1, 0), ("ЗЕЛЕНИК", 1, 0), ("БУКОВЕЦ", 1, 0), ("ГОРЕНЕЦ", 1, 0),
    ("ДОЛЕЦ", 1, 0), ("КАМЕНЕЦ", 1, 0), ("ЛИПЕЦ", 1, 0), ("МОРАВЕЦ", 1, 0),
    ("ОРЕХОВЕЦ", 1, 0), ("РУДЕЦ", 1, 0), ("СЛАВЕЦ", 1, 0), ("СТАРЕЦ", 1, 0),
    ("ВРХОВЕЦ", 1, 0), ("ДОБРЕНКА", 1, 0), ("БЛАТЕНКА", 1, 0), ("КОСТЕЛЕЦ", 1, 0),
    ("ВИСОКА", 1, 0), ("ДОЛНИ", 1, 0), ("ГОРНИ", 1, 0), ("СТРЖИБРО", 1, 0),
    ("ПОГЛЕД", 1, 0), ("ЗЛАТКА", 1, 0), ("СРЕБРКА", 1, 0), ("ДРОЗДКА", 1, 0),

    # --- Czech / Slovak transliterated to Cyrillic: villages (class=1) ---
    ("КРАЛОВИЦЕ", 1, 1), ("БОРОВИЦЕ", 1, 1), ("БЛАТНИЦЕ", 1, 1), ("ДОБРОВИЦЕ", 1, 1),
    ("ДОЛНИЦЕ", 1, 1), ("ДУБНИЦЕ", 1, 1), ("ГОРИЦЕ", 1, 1), ("КАМЕНИЦЕ", 1, 1),
    ("КОСТНИЦЕ", 1, 1), ("КРЕМЕНИЦЕ", 1, 1), ("ЛИПНИЦЕ", 1, 1), ("ЛИТОМЕРИЦЕ", 1, 1),
    ("ЛУБНИЦЕ", 1, 1), ("ЛУЖИЦЕ", 1, 1), ("МОРАВИЦЕ", 1, 1), ("ОСТРОВИЦЕ", 1, 1),
    ("ПРАХАТИЦЕ", 1, 1), ("РАКОВИЦЕ", 1, 1), ("РОЗНИЦЕ", 1, 1), ("РУДНИЦЕ", 1, 1),
    ("СЛАВНИЦЕ", 1, 1), ("СМЕТИЦЕ", 1, 1), ("СОКОЛНИЦЕ", 1, 1), ("СТАРИЦЕ", 1, 1),
    ("СТРЕЛЬНИЦЕ", 1, 1), ("СВИТНИЦЕ", 1, 1), ("ТЕПЛИЦЕ", 1, 1), ("ТИШНИЦЕ", 1, 1),
    ("ВЛАШИЦЕ", 1, 1), ("ВРБНИЦЕ", 1, 1), ("ВЫШНИЦЕ", 1, 1), ("ЗЛАТНИЦЕ", 1, 1),
    ("БЛАТНО", 1, 1), ("БРЖЕЗНО", 1, 1), ("ДОБРОНО", 1, 1), ("ДУБНО", 1, 1),
    ("КЛАДНО", 1, 1), ("ЛИПНО", 1, 1), ("ЛОМНО", 1, 1), ("ЛУЧНО", 1, 1),
    ("МИЛИНО", 1, 1), ("ОСТРНО", 1, 1), ("ПОЛНО", 1, 1), ("РАДНО", 1, 1),
    ("РОЗНО", 1, 1), ("СЛАВНО", 1, 1), ("СМЕТНО", 1, 1), ("СТАРНО", 1, 1),
    ("СТРЖИЖНО", 1, 1), ("ТЕМНО", 1, 1), ("ВРБНО", 1, 1), ("ЗЕЛЕНО", 1, 1),
    ("БЕРЕЗАНЫ", 1, 1), ("ДОЛИНЫ", 1, 1), ("КАМЕНАРЫ", 1, 1), ("КРЕМАРЫ", 1, 1),
    ("ЛЕТНЯНЫ", 1, 1), ("ЛУЖАНЫ", 1, 1), ("МОРАВЯНЫ", 1, 1), ("ОСТРЯНЫ", 1, 1),
    ("ПОЛЯНЫ", 1, 1), ("РАДОВЯНЫ", 1, 1), ("СЕДЛЯНЫ", 1, 1), ("СЛАВЯНЫ", 1, 1),
    ("БОГУСЛАВ", 1, 1), ("БРАНИСЛАВ", 1, 1), ("ВЛАДИСЛАВ", 1, 1), ("МИРОСЛАВ", 1, 1),
    ("РАДОСЛАВ", 1, 1), ("ЯРОСЛАВ", 1, 1), ("ВЫШЕГРАД", 1, 1), ("ДОБРАВА", 1, 1),
    ("КРАСНЯНЫ", 1, 1), ("МОКРАНЫ", 1, 1), ("ВРБЯНЫ", 1, 1), ("ЗЛАТЯНЫ", 1, 1),

    # --- Czech / Slovak transliterated to Cyrillic: towns (class=2) ---
    ("ДОБРИШ", 1, 2), ("ВЫШКОВ", 1, 2), ("СЛАВКОВ", 1, 2), ("РАКОВНИК", 1, 2),
    ("МЕЛЬНИК", 1, 2), ("СОКОЛОВ", 1, 2), ("БЕНЕШОВ", 1, 2), ("БРЖЕЗОВ", 1, 2),
    ("ГОРЖОВ", 1, 2), ("ЗЛИН", 1, 2), ("ОПАВА", 1, 2), ("ОЛОМОУЦ", 1, 2),
    ("ОСТРАВА", 1, 2), ("ПЛЬЗЕНЬ", 1, 2), ("ЛИБЕРЕЦ", 1, 2), ("ТАБОР", 1, 2),
    ("ПИСЕК", 1, 2), ("КОЛИН", 1, 2), ("КЛАТОВИ", 1, 2), ("ДОМАЖЛИЦЕ", 1, 2),
    ("КАРЛОВИ", 1, 2), ("ХАВИРЖОВ", 1, 2), ("КАРВИНА", 1, 2), ("ТЕШИНЫ", 1, 2),
    ("ФРЫДЕК", 1, 2), ("ВСЕТИН", 1, 2), ("ПЕРОВ", 1, 2), ("ПРОСТЕЙОВ", 1, 2),
    ("КРОМЕРЖИЖ", 1, 2), ("ЗНОЙМО", 1, 2), ("БРЖЕЦЛАВ", 1, 2), ("ГОДОНИН", 1, 2),
    ("УГЕРСК", 1, 2), ("ШУМПЕРК", 1, 2), ("ЕСЕНИК", 1, 2), ("ТРШИНЕЦ", 1, 2),
    ("КРНОВ", 1, 2), ("ПОЛУБНЫ", 1, 2), ("ЧЕШСКИ", 1, 2), ("БУДЕЙОВИЦЕ", 1, 2),
    ("ТРШЕБОНЬ", 1, 2), ("ИНДРЖИХОВ", 1, 2), ("ПЕЛЬГРЖИМОВ", 1, 2), ("ЙИГЛАВА", 1, 2),
    ("ТРШЕБИЧ", 1, 2), ("ГАВЛИЧКОВ", 1, 2), ("ХРУДИМ", 1, 2), ("ПАРДУБИЦЕ", 1, 2),
    ("СВИТАВИ", 1, 2), ("НАХОД", 1, 2), ("ТРУТНОВ", 1, 2), ("ЙИЧИН", 1, 2),
    ("СЕМЕЛИ", 1, 2), ("ТУРНОВ", 1, 2), ("ЛОУНИ", 1, 2), ("ЖАТЕЦ", 1, 2),
    ("МОСТ", 1, 2), ("ДЕЧИН", 1, 2), ("БОРЕК", 1, 2), ("СЛАНЫ", 1, 2),
    ("БЕРОУН", 1, 2), ("ПРЖИБРАМ", 1, 2), ("РОКИЦАНИ", 1, 2), ("ХЕБ", 1, 2),
    ("АШ", 1, 2), ("ТАХОВ", 1, 2), ("СТРЖАКОНИЦЕ", 1, 2), ("ВЛАШИМ", 1, 2),
    ("НИМБУРК", 1, 2), ("ПОДЕБРАДИ", 1, 2), ("КУТНА", 1, 2), ("ЧАСЛАВ", 1, 2),
    ("ЛИТОМЫШЛЬ", 1, 2), ("ЖИЛИНА", 1, 2), ("НИТРА", 1, 2), ("ТРНАВА", 1, 2),
    ("ТРЕНЧИН", 1, 2), ("МАРТИН", 1, 2), ("ЗВОЛЕН", 1, 2), ("ПОПРАД", 1, 2),
    ("ПРЕШОВ", 1, 2), ("КОШИЦЕ", 1, 2), ("ЛУЧЕНЕЦ", 1, 2), ("ЛЕВИЦЕ", 1, 2),
    ("КОМАРНО", 1, 2), ("МИХАЛОВЦЕ", 1, 2), ("ГУМЕННЕ", 1, 2), ("БАРДЕЙОВ", 1, 2),
    ("СПИШ", 1, 2), ("КАМЕНСК", 1, 2), ("БОГОРОВСК", 1, 2), ("СЛАВГОРОД", 1, 2),
]


def encode_word(word):
    ids = []
    for ch in word:
        if ch not in CHAR_TO_ID:
            raise ValueError(f"Unsupported char {ch!r} in {word!r}")
        ids.append(CHAR_TO_ID[ch])
    return ids


def cond_vec(flavor, cls):
    is_cz = 1.0 if flavor == 1 else 0.0
    is_ru = 1.0 if flavor == 0 else 0.0
    is_ham = 1.0 if cls == 0 else 0.0
    is_town = 1.0 if cls == 2 else 0.0
    return [is_cz, is_ru, is_ham, is_town]


def build_dataset():
    examples = []
    for word, flavor, cls in CORPUS:
        ids = encode_word(word)
        if len(ids) < 3 or len(ids) > 13:
            continue
        c = cond_vec(flavor, cls)
        ctx = [0] * CTX
        for y in ids + [0]:
            examples.append((list(ctx), c, y))
            ctx = ctx[1:] + [y]
    return examples


def train(examples, seed=1337, epochs=65, lr=0.045, wd=1.5e-4, batch_size=64):
    rng = random.Random(seed)

    def init_mat(rows, cols, scale):
        return [[rng.gauss(0.0, scale) for _ in range(cols)] for _ in range(rows)]

    # Parameter shapes:
    # emb[VOCAB][EMB]
    # w1[HIDDEN][IN_DIM], b1[HIDDEN]
    # w2[OUT_DIM][HIDDEN], b2[OUT_DIM]
    emb = init_mat(VOCAB, EMB, 0.35)
    w1 = init_mat(HIDDEN, IN_DIM, 1.0 / math.sqrt(IN_DIM))
    b1 = [0.0] * HIDDEN
    w2 = init_mat(OUT_DIM, HIDDEN, 0.5 / math.sqrt(HIDDEN))
    b2 = [0.0] * OUT_DIM

    # Use numpy if available for fast training
    try:
        import numpy as np
        return train_numpy(np, examples, emb, w1, b1, w2, b2, rng, epochs, lr, wd, batch_size)
    except ImportError:
        return train_pure(examples, emb, w1, b1, w2, b2, rng, epochs, lr, wd, batch_size)


def train_numpy(np, examples, emb_l, w1_l, b1_l, w2_l, b2_l, rng, epochs, lr, wd, batch_size):
    emb = np.array(emb_l, dtype=np.float64)
    w1 = np.array(w1_l, dtype=np.float64)
    b1 = np.array(b1_l, dtype=np.float64)
    w2 = np.array(w2_l, dtype=np.float64)
    b2 = np.array(b2_l, dtype=np.float64)

    n = len(examples)
    xs = np.array([e[0] for e in examples], dtype=np.int64)
    cs = np.array([e[1] for e in examples], dtype=np.float64)
    ys = np.array([e[2] for e in examples], dtype=np.int64)

    # Adam state
    params = [emb, w1, b1, w2, b2]
    m = [np.zeros_like(p) for p in params]
    v = [np.zeros_like(p) for p in params]
    beta1, beta2, eps = 0.9, 0.999, 1e-8
    step = 0
    order = list(range(n))

    last_loss = 0.0
    for ep in range(epochs):
        rng.shuffle(order)
        total_loss = 0.0
        cur_lr = 0.012 if ep < epochs * 0.6 else (0.005 if ep < epochs * 0.85 else 0.002)
        for start in range(0, n, batch_size):
            idx = order[start:start + batch_size]
            bs = len(idx)
            xb = xs[idx]
            cb = cs[idx]
            yb = ys[idx]

            # Forward
            eb = emb[xb].reshape(bs, CTX * EMB)
            inp = np.concatenate([eb, cb], axis=1)  # (bs, IN_DIM)
            z1 = inp @ w1.T + b1
            h1 = np.tanh(z1)
            logits = h1 @ w2.T + b2
            logits -= logits.max(axis=1, keepdims=True)
            ex = np.exp(logits)
            probs = ex / ex.sum(axis=1, keepdims=True)
            loss = -np.log(np.maximum(probs[np.arange(bs), yb], 1e-12)).sum()
            total_loss += float(loss)

            # Backward
            dlogits = probs
            dlogits[np.arange(bs), yb] -= 1.0
            dlogits /= bs

            gw2 = dlogits.T @ h1 + wd * w2
            gb2 = dlogits.sum(axis=0)
            dh1 = dlogits @ w2
            dz1 = dh1 * (1.0 - h1 * h1)
            gw1 = dz1.T @ inp + wd * w1
            gb1 = dz1.sum(axis=0)
            dinp = dz1 @ w1
            deb = dinp[:, :CTX * EMB].reshape(bs, CTX, EMB)
            gemb = wd * emb
            for c_i in range(CTX):
                np.add.at(gemb, xb[:, c_i], deb[:, c_i, :])

            grads = [gemb, gw1, gb1, gw2, gb2]
            step += 1
            for p, g, mi, vi in zip(params, grads, m, v):
                mi[:] = beta1 * mi + (1.0 - beta1) * g
                vi[:] = beta2 * vi + (1.0 - beta2) * (g * g)
                mhat = mi / (1.0 - beta1 ** step)
                vhat = vi / (1.0 - beta2 ** step)
                p -= cur_lr * mhat / (np.sqrt(vhat) + eps)

        last_loss = total_loss / n
        if (ep + 1) in (1, 15, 30, 45, epochs):
            print(f"epoch {ep + 1:3d}/{epochs}: loss = {last_loss:.4f}", file=sys.stderr)

    return emb.tolist(), w1.tolist(), b1.tolist(), w2.tolist(), b2.tolist(), last_loss


def train_pure(examples, emb, w1, b1, w2, b2, rng, epochs, lr, wd, batch_size):
    n = len(examples)
    order = list(range(n))
    last_loss = 0.0
    for ep in range(epochs):
        rng.shuffle(order)
        total_loss = 0.0
        cur_lr = lr * (0.35 if ep >= epochs * 0.65 else 1.0)
        for i in order:
            ctx, cond, y = examples[i]
            inp = []
            for cid in ctx:
                inp.extend(emb[cid])
            inp.extend(cond)
            h1 = [0.0] * HIDDEN
            for j in range(HIDDEN):
                s = b1[j]
                row = w1[j]
                for k in range(IN_DIM):
                    s += row[k] * inp[k]
                h1[j] = math.tanh(s)
            logits = [0.0] * OUT_DIM
            mx = -1e30
            for j in range(OUT_DIM):
                s = b2[j]
                row = w2[j]
                for k in range(HIDDEN):
                    s += row[k] * h1[k]
                logits[j] = s
                if s > mx:
                    mx = s
            ex = [math.exp(v - mx) for v in logits]
            sm = sum(ex)
            probs = [v / sm for v in ex]
            total_loss += -math.log(max(probs[y], 1e-12))
            dlog = probs
            dlog[y] -= 1.0
            dh1 = [0.0] * HIDDEN
            for j in range(OUT_DIM):
                dl = dlog[j]
                b2[j] -= cur_lr * dl
                row = w2[j]
                for k in range(HIDDEN):
                    dh1[k] += dl * row[k]
                    row[k] -= cur_lr * (dl * h1[k] + wd * row[k])
            dinp = [0.0] * IN_DIM
            for j in range(HIDDEN):
                dz = dh1[j] * (1.0 - h1[j] * h1[j])
                b1[j] -= cur_lr * dz
                row = w1[j]
                for k in range(IN_DIM):
                    dinp[k] += dz * row[k]
                    row[k] -= cur_lr * (dz * inp[k] + wd * row[k])
            for c_i in range(CTX):
                cid = ctx[c_i]
                base = c_i * EMB
                erow = emb[cid]
                for k in range(EMB):
                    erow[k] -= cur_lr * (dinp[base + k] + wd * erow[k])
        last_loss = total_loss / n
        if (ep + 1) in (1, 15, 30, 45, epochs):
            print(f"epoch {ep + 1:3d}/{epochs}: loss = {last_loss:.4f}", file=sys.stderr)
    return emb, w1, b1, w2, b2, last_loss


def quantize_matrix(mat):
    flat = [x for row in mat for x in row]
    max_abs = max(abs(x) for x in flat)
    if max_abs < 1e-9:
        max_abs = 1.0
    # Store scale = (max_abs / 127.0) * Q_SCALE^2 so that q * scale / Q_SCALE approximates float * Q_SCALE
    # Better: store scale_q10 = round((max_abs / 127.0) * Q_SCALE) as i32!
    # Then (i8_val * scale_q10) is already in Q10!
    scale_q10 = max(1, int(round((max_abs / 127.0) * Q_SCALE)))
    eff_step = scale_q10 / Q_SCALE
    q = []
    for x in flat:
        v = int(round(x / eff_step))
        if v > 127:
            v = 127
        elif v < -127:
            v = -127
        q.append(v)
    return q, scale_q10


def quantize_vec_q10(vec):
    return [int(round(x * Q_SCALE)) for x in vec]


def build_tanh_lut():
    # x in [-4.0, +4.0], 256 entries, scaled by Q_SCALE (1024)
    lut = []
    for i in range(256):
        x = -4.0 + 8.0 * (i / 255.0)
        lut.append(int(round(math.tanh(x) * Q_SCALE)))
    return lut


def build_exp_lut():
    # d = logit - max_logit in [-8.0, 0.0], 256 entries, scaled by EXP_SCALE (4096)
    lut = []
    for i in range(256):
        d = -8.0 + 8.0 * (i / 255.0)
        lut.append(max(1, int(round(math.exp(d) * EXP_SCALE))))
    return lut


def fixed_sample(q_emb, emb_s, q_w1, w1_s, q_b1, q_w2, w2_s, q_b2, tanh_lut, exp_lut, rng, flavor, cls, temp_q10=840):
    def tanh_q10(x_q10):
        # Map [-4096, 4096] -> [0, 255]
        if x_q10 <= -4096:
            return tanh_lut[0]
        if x_q10 >= 4096:
            return tanh_lut[255]
        idx = ((x_q10 + 4096) * 255) // 8192
        return tanh_lut[idx]

    def exp_q12(d_q10):
        # d_q10 <= 0; map [-8192, 0] -> [0, 255]
        if d_q10 <= -8192:
            return 0
        if d_q10 >= 0:
            return exp_lut[255]
        idx = ((d_q10 + 8192) * 255) // 8192
        return exp_lut[idx]

    ctx = [0] * CTX
    cond = [
        1024 if flavor == 1 else 0,
        1024 if flavor == 0 else 0,
        1024 if cls == 0 else 0,
        1024 if cls == 2 else 0,
    ]
    out = []
    for _ in range(16):
        inp = []
        for cid in ctx:
            base = cid * EMB
            for k in range(EMB):
                inp.append(q_emb[base + k] * emb_s)
        inp.extend(cond)
        h = []
        for j in range(HIDDEN):
            acc = 0
            base = j * IN_DIM
            for k in range(IN_DIM):
                acc += q_w1[base + k] * inp[k]
            z = q_b1[j] + ((acc * w1_s) // Q_SCALE)
            h.append(tanh_q10(z))
        logits = []
        mx = -10**9
        for j in range(OUT_DIM):
            acc = 0
            base = j * HIDDEN
            for k in range(HIDDEN):
                acc += q_w2[base + k] * h[k]
            l = q_b2[j] + ((acc * w2_s) // Q_SCALE)
            l = (l * 1024) // temp_q10
            logits.append(l)
            if l > mx:
                mx = l
        weights = [exp_q12(l - mx) for l in logits]
        total = sum(weights)
        r = rng.randrange(total)
        cur = 0
        nxt = 0
        for j, w in enumerate(weights):
            cur += w
            if r < cur:
                nxt = j
                break
        if nxt == 0:
            break
        out.append(nxt)
        ctx = ctx[1:] + [nxt]
    return "".join(ALPHABET[i] for i in out)


def format_array(name, ty, vals, per_line=16):
    lines = [f"pub const {name}: [{ty}; {len(vals)}] = ["]
    for i in range(0, len(vals), per_line):
        chunk = ", ".join(str(v) for v in vals[i:i + per_line])
        lines.append(f"    {chunk},")
    lines.append("];")
    return "\n".join(lines)


def main():
    repo = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    out_path = os.path.join(repo, "examples", "worldgen", "src", "townname_weights.rs")
    examples = build_dataset()
    print(f"corpus: {len(CORPUS)} names, {len(examples)} training examples", file=sys.stderr)
    emb, w1, b1, w2, b2, loss = train(examples)

    q_emb, emb_s = quantize_matrix(emb)
    q_w1, w1_s = quantize_matrix(w1)
    q_b1 = quantize_vec_q10(b1)
    q_w2, w2_s = quantize_matrix(w2)
    q_b2 = quantize_vec_q10(b2)
    tanh_lut = build_tanh_lut()
    exp_lut = build_exp_lut()

    # Check fixed-point samples
    srng = random.Random(42)
    samples = []
    for flavor, fname in [(0, "RU"), (1, "CZ")]:
        for cls, cname in [(0, "hamlet"), (1, "village"), (2, "town")]:
            words = []
            tries = 0
            while len(words) < 6 and tries < 80:
                tries += 1
                w = fixed_sample(q_emb, emb_s, q_w1, w1_s, q_b1, q_w2, w2_s, q_b2, tanh_lut, exp_lut, srng, flavor, cls)
                if 5 <= len(w) <= 12 and " " not in w and "-" not in w:
                    words.append(w)
            line = f"{fname}/{cname}: " + ", ".join(words)
            print(line, file=sys.stderr)
            samples.append(line)

    header = [
        "// townname_weights - generated by tools/train-townname-nn.py (do not hand-edit).",
        "// 4-char context MLP for Russian/Czech-flavored Cyrillic settlement names, quantized to i8",
        "// with Q10 integer scales (1024 = 1.0) and integer LUTs for tanh and exp (zero floats).",
        f"// Corpus: {len(CORPUS)} names ({len(examples)} examples), final cross-entropy loss: {loss:.4f}.",
        f"// Params: {len(q_emb) + len(q_w1) + len(q_b1) + len(q_w2) + len(q_b2)} total.",
        "",
        f"pub const NN_VOCAB: usize = {VOCAB};",
        f"pub const NN_CTX: usize = {CTX};",
        f"pub const NN_EMB: usize = {EMB};",
        f"pub const NN_COND: usize = {COND};",
        f"pub const NN_IN: usize = {IN_DIM};",
        f"pub const NN_HIDDEN: usize = {HIDDEN};",
        f"pub const NN_OUT: usize = {OUT_DIM};",
        f"pub const NN_Q: i32 = {Q_SCALE};",
        "",
        f"pub const EMB_SCALE: i32 = {emb_s};",
        f"pub const W1_SCALE: i32 = {w1_s};",
        f"pub const W2_SCALE: i32 = {w2_s};",
        "",
        format_array("EMB", "i8", q_emb, 24),
        "",
        format_array("W1", "i8", q_w1, 24),
        "",
        format_array("B1", "i32", q_b1, 16),
        "",
        format_array("W2", "i8", q_w2, 24),
        "",
        format_array("B2", "i32", q_b2, 16),
        "",
        format_array("TANH_LUT", "i16", tanh_lut, 16),
        "",
        format_array("EXP_LUT", "u16", exp_lut, 16),
        "",
    ]

    with open(out_path, "w", encoding="ascii") as f:
        f.write("\n".join(header))
    print(f"wrote {out_path} ({os.path.getsize(out_path)} bytes)", file=sys.stderr)


if __name__ == "__main__":
    main()
