// The types of puzzles in the order of the library: groups, and in each the name in the data and what it means. On the page a
// name begins with a capital letter, and words.js has it so.
const GROUPS = [
  ["prepare", "Preparing the strike", [
    ["lure", "A black piece has to capture and lands where it is taken or locked."],
    ["every piece lured", "Every piece of the big strike was brought to its square by a capture."],
    ["take away", "A black piece has to capture, and White needs the square that it leaves."],
    ["open door", "A black piece is pulled off the last row, and a white man becomes a king there."],
    ["clearing the way", "White gives up a piece that stands in the way of the strike."],
    ["clearing twice", "Two or more white pieces get out of the way of one strike."],
    ["perforating strike", "A first capture removes a black piece that would stop the strike."],
  ]],
  ["time", "Winning time", [
    ["free tempo", "Black has to capture already. White makes a useful move first, and then Black makes the same capture."],
    ["tempo kept", "Black attacks a piece, White offers another one, and the first is still attacked afterwards."],
    ["two tempi", "White wins a free move twice or more."],
    ["choice removed", "A free move of White leaves Black fewer captures to choose from."],
    ["counter-blow", "Black attacks at the start; White does not save the piece but strikes back."],
  ]],
  ["quiet", "Quiet moves", [
    ["quiet move", "White captures nothing and gives nothing; Black may play anything, and nothing helps."],
    ["quiet threat", "A quiet move that threatens to capture at once."],
    ["two quiet moves", "Two or more quiet moves before the strike."],
    ["breakthrough", "A man walks to the last row, becomes a king and strikes."],
    ["firing square", "A king moves quietly to the square from which it strikes."],
    ["ambush", "A king steps back along its line and waits for a piece to come onto it."],
    ["line shut", "A white piece steps into the line of a black king, which then has nothing to take."],
    ["fork (lyubki)", "A white piece steps between two black ones and attacks both."],
    ["chase", "An attacked black man runs away and is caught later by a bigger capture."],
    ["counter-combination", "Black quietly offers a piece that White could not take before. White takes it, Black strikes back, and White still wins."],
    ["crown refused", "A man could become a king at once, but another move is right."],
    ["crown delayed", "A man could become a king at once, waits, and does it later."],
  ]],
  ["black", "Catching a black king", [
    ["crowned and caught", "A black man becomes a king, and White takes it."],
    ["free crowning", "White lets a black man walk to the last row and become a king."],
    ["king on a leash", "A black king has to capture again and again until it is taken."],
    ["two kings caught", "White takes two black kings or more."],
    ["staircase of kings", "White takes a king, another king takes the piece that did it, and White’s next capture takes that king too."],
    ["barrier", "A black man leaves its own king only one square to land on, and there the king is taken at once."],
    ["Turkish strike", "Pieces already taken stay on the board until the move ends, and they stop the black king."],
    ["arch", "While a black king has to go on capturing, White makes a free move."],
    ["stopped at the last step", "The strike takes a man that was one step away from becoming a king."],
    ["walled-in king", "At the end a black king stands on the board and cannot move."],
  ]],
  ["white", "White’s own king", [
    ["new king", "A white man reaches the last row and becomes a king."],
    ["king in mid-capture", "A man becomes a king in the middle of a capture and goes on as a king."],
    ["king given", "White gives up a king."],
    ["king as bait", "A white king offers itself by a quiet move."],
    ["phoenix", "A white king is taken, and later another man becomes a king."],
    ["two men crowned", "Two white men become kings."],
    ["three men crowned", "Three white men or more become kings."],
  ]],
  ["captures", "Which capture, and when", [
    ["smaller capture", "White could take more pieces, but the smaller capture is right."],
    ["exact landing", "The capture could end on several squares, and only one is right."],
    ["not yet", "A piece could capture now; another one moves first, and then it takes more."],
    ["capture in between", "White captures once before the big strike."],
    ["two strikes", "White makes two captures of three pieces or more."],
    ["one piece strikes twice", "The same white piece captures in two moves running."],
    ["rebound", "White captures, Black takes back, and the next white strike takes that piece too."],
  ]],
  ["leading", "Leading Black about", [
    ["recall", "A black man captures one way and then has to capture back the other way."],
    ["there and back", "A black piece captures and comes back to where it was."],
    ["walk", "One black piece is led across the board by three captures running."],
    ["bridge", "A black man captures backwards and lands in front of the white man that begins with it."],
    ["open hatch", "White steps aside, and Black has to capture over the empty square."],
    ["line opened to a king", "White steps aside and opens a line on which a black king has to capture."],
    ["heel strike", "A white man captures backwards, and Black has to capture over the square it left."],
    ["hole left by a gift", "Black takes a piece, and the next black capture goes over the hole."],
    ["big gift", "White lets Black take three pieces or more at once."],
    ["long row of gifts", "White gives something away five moves running, or more."],
    ["two takers", "Two black pieces can take what White offers, and either way White wins."],
    ["either way", "One black piece can capture in two different ways, and both lose."],
  ]],
  ["shape", "The way of the strike", [
    ["big strike", "The strike takes five pieces or more."],
    ["loop", "The strike crosses its own way."],
    ["circle", "The strike ends where it began."],
    ["stairs", "The strike turns after every piece, like a staircase."],
    ["arrow", "A man takes three pieces or more in one straight line."],
    ["backwards", "A man takes two pieces or more, all of them backwards."],
  ]],
  ["ending", "How it ends", [
    ["lock", "Black still has pieces, but none of them can move."],
    ["own jailer", "A black piece that had to capture stands in the way of another one at the end."],
    ["zugzwang", "Black must move, and every move loses. If Black could pass, White would not win."],
    ["zugzwang finish", "At the end Black must move, and after every move White captures."],
    ["one against one", "One piece each at the end: Black must move and is taken."],
    ["king hunt", "After the strike a white king still needs two quiet moves or more to catch the rest."],
    ["return fire", "Black answers the strike by taking two pieces or with a new king, and still loses."],
    ["all but one given", "White started with four pieces or more, and only one is left."],
  ]],
];
const TYPES = new Map(GROUPS.flatMap(([, , list]) => list));
const named = type => type[0].toUpperCase() + type.slice(1), nameOf = type => T(named(type)), saysOf = type => T(TYPES.get(type));

// Their words stand here and not in words.js, which every page loads.
if (typeof WORDS !== "undefined") Object.assign(WORDS, {
  "Preparing the strike": ["Підготовка удару", "Подготовка удара"],
  "Lure": ["Завлікання", "Завлечение"],
  "A black piece has to capture and lands where it is taken or locked.":
    ["Чорна шашка мусить бити й стає туди, де її поб’ють або замкнуть.",
     "Чёрная шашка вынуждена бить и встаёт туда, где её побьют или запрут."],
  "Every piece lured": ["Усі шашки завлечено", "Все шашки завлечены"],
  "Every piece of the big strike was brought to its square by a capture.":
    ["Кожна шашка, яку бере великий удар, стала на своє поле після взяття.",
     "Каждая шашка, которую берёт большой удар, встала на своё поле после взятия."],
  "Take away": ["Відволікання", "Отвлечение"],
  "A black piece has to capture, and White needs the square that it leaves.":
    ["Чорна шашка мусить бити, а білим потрібне поле, з якого вона пішла.",
     "Чёрная шашка вынуждена бить, а белым нужно поле, с которого она ушла."],
  "Open door": ["Відкриття дамкового поля", "Вскрытие дамочного поля"],
  "A black piece is pulled off the last row, and a white man becomes a king there.":
    ["Чорну шашку стягують з останнього ряду, і там біла проста стає дамкою.",
     "Чёрную шашку уводят с последнего ряда, и там белая простая становится дамкой."],
  "Clearing the way": ["Звільнення шляху", "Освобождение пути"],
  "White gives up a piece that stands in the way of the strike.":
    ["Білі віддають шашку, яка стоїть на шляху удару.",
     "Белые отдают шашку, которая стоит на пути удара."],
  "Clearing twice": ["Подвійне звільнення шляху", "Двойное освобождение пути"],
  "Two or more white pieces get out of the way of one strike.":
    ["Дві білі шашки або більше звільняють шлях для одного удару.",
     "Две белые шашки или больше освобождают путь для одного удара."],
  "Perforating strike": ["Зняття перешкоди", "Снятие помехи"],
  "A first capture removes a black piece that would stop the strike.":
    ["Перше взяття прибирає чорну шашку, яка зупинила б удар.",
     "Первое взятие убирает чёрную шашку, которая остановила бы удар."],
  "Winning time": ["Виграш темпу", "Выигрыш темпа"],
  "Free tempo": ["Вільний темп", "Свободный темп"],
  "Black has to capture already. White makes a useful move first, and then Black makes the same capture.":
    ["Чорні вже мусять бити. Білі спершу роблять корисний хід, а потім чорні б’ють так само.",
     "Чёрные уже обязаны бить. Белые сначала делают полезный ход, а потом чёрные бьют так же."],
  "Tempo kept": ["Збережений темп", "Сохранённый темп"],
  "Black attacks a piece, White offers another one, and the first is still attacked afterwards.":
    ["Чорні нападають на шашку, білі віддають іншу, а перша й далі під ударом.",
     "Чёрные нападают на шашку, белые отдают другую, а первая по-прежнему под ударом."],
  "Two tempi": ["Два темпи", "Два темпа"],
  "White wins a free move twice or more.":
    ["Білі виграють вільний хід двічі або більше.",
     "Белые выигрывают свободный ход дважды или больше."],
  "Choice removed": ["Обмеження вибору", "Ограничение выбора"],
  "A free move of White leaves Black fewer captures to choose from.":
    ["Вільний хід білих залишає чорним менше взять на вибір.",
     "Свободный ход белых оставляет чёрным меньше взятий на выбор."],
  "Counter-blow": ["Контрудар", "Контрудар"],
  "Black attacks at the start; White does not save the piece but strikes back.":
    ["Чорні нападають із самого початку, а білі не рятують шашку, а б’ють у відповідь.",
     "Чёрные нападают с самого начала, а белые не спасают шашку, а бьют в ответ."],
  "Quiet moves": ["Тихі ходи", "Тихие ходы"],
  "Quiet move": ["Тихий хід", "Тихий ход"],
  "White captures nothing and gives nothing; Black may play anything, and nothing helps.":
    ["Білі нічого не б’ють і не віддають; чорні ходять як хочуть, але це не допомагає.",
     "Белые ничего не бьют и не отдают; чёрные ходят как хотят, но это не помогает."],
  "Quiet threat": ["Тиха загроза", "Тихая угроза"],
  "A quiet move that threatens to capture at once.":
    ["Тихий хід, після якого білі погрожують одразу бити.",
     "Тихий ход, после которого белые угрожают сразу бить."],
  "Two quiet moves": ["Два тихі ходи", "Два тихих хода"],
  "Two or more quiet moves before the strike.":
    ["Два тихі ходи або більше перед ударом.",
     "Два тихих хода или больше перед ударом."],
  "Breakthrough": ["Прорив", "Прорыв"],
  "A man walks to the last row, becomes a king and strikes.":
    ["Проста йде на останній ряд, стає дамкою й завдає удару.",
     "Простая идёт на последний ряд, становится дамкой и наносит удар."],
  "Firing square": ["Вогнева позиція", "Огневая позиция"],
  "A king moves quietly to the square from which it strikes.":
    ["Дамка тихо стає на поле, з якого завдасть удару.",
     "Дамка тихо встаёт на поле, с которого нанесёт удар."],
  "Ambush": ["Засідка", "Засада"],
  "A king steps back along its line and waits for a piece to come onto it.":
    ["Дамка відступає вздовж своєї лінії й чекає, поки на ній з’явиться шашка.",
     "Дамка отступает по своей линии и ждёт, пока на ней появится шашка."],
  "Line shut": ["Перекриття лінії", "Перекрытие линии"],
  "A white piece steps into the line of a black king, which then has nothing to take.":
    ["Біла шашка стає на лінію чорної дамки, і тій нема чого бити.",
     "Белая шашка встаёт на линию чёрной дамки, и той нечего бить."],
  "Fork (lyubki)": ["Любки (вилка)", "Любки (вилка)"],
  "A white piece steps between two black ones and attacks both.":
    ["Біла шашка стає між двома чорними й нападає на обидві.",
     "Белая шашка встаёт между двумя чёрными и нападает на обе."],
  "Chase": ["Погоня", "Погоня"],
  "An attacked black man runs away and is caught later by a bigger capture.":
    ["Чорна шашка тікає від нападу, але згодом її бере більший удар.",
     "Чёрная шашка убегает от нападения, но позже её берёт больший удар."],
  "Counter-combination": ["Контркомбінація", "Контркомбинация"],
  "Black quietly offers a piece that White could not take before. White takes it, Black strikes back, and White still wins.":
    ["Чорні тихим ходом віддають шашку, якої білі досі не могли побити. Білі її беруть, чорні б’ють у відповідь, та білі все одно виграють.",
     "Чёрные тихим ходом отдают шашку, которую белые раньше не могли побить. Белые её берут, чёрные бьют в ответ, но белые всё равно выигрывают."],
  "Crown refused": ["Відмова від дамки", "Отказ от дамки"],
  "A man could become a king at once, but another move is right.":
    ["Проста могла б одразу стати дамкою, але правильний інший хід.",
     "Простая могла бы сразу стать дамкой, но правильный ход другой."],
  "Crown delayed": ["Відкладена дамка", "Отложенная дамка"],
  "A man could become a king at once, waits, and does it later.":
    ["Проста могла б одразу стати дамкою, але чекає й робить це пізніше.",
     "Простая могла бы сразу стать дамкой, но ждёт и делает это позже."],
  "Catching a black king": ["Спіймати чорну дамку", "Поймать чёрную дамку"],
  "Crowned and caught": ["Спіймана нова дамка", "Пойманная новая дамка"],
  "A black man becomes a king, and White takes it.":
    ["Чорна проста стає дамкою, і білі її беруть.",
     "Чёрная простая становится дамкой, и белые её берут."],
  "Free crowning": ["Пропуск у дамки", "Пропуск в дамки"],
  "White lets a black man walk to the last row and become a king.":
    ["Білі дають чорній простій спокійно пройти в дамки.",
     "Белые дают чёрной простой спокойно пройти в дамки."],
  "King on a leash": ["Дамка на повідку", "Дамка на поводке"],
  "A black king has to capture again and again until it is taken.":
    ["Чорна дамка мусить бити знову й знову, доки її не поб’ють.",
     "Чёрная дамка вынуждена бить снова и снова, пока её не побьют."],
  "Two kings caught": ["Дві спіймані дамки", "Две пойманные дамки"],
  "White takes two black kings or more.":
    ["Білі беруть дві чорні дамки або більше.",
     "Белые берут две чёрные дамки или больше."],
  "Staircase of kings": ["Сходи з дамок", "Лестница из дамок"],
  "White takes a king, another king takes the piece that did it, and White’s next capture takes that king too.":
    ["Білі беруть дамку, інша дамка б’є шашку, яка це зробила, і наступним взяттям білі беруть і цю дамку.",
     "Белые берут дамку, другая дамка бьёт шашку, которая это сделала, и следующим взятием белые берут и эту дамку."],
  "Barrier": ["Шлагбаум", "Шлагбаум"],
  "A black man leaves its own king only one square to land on, and there the king is taken at once.":
    ["Чорна проста залишає своїй дамці лише одне поле для зупинки, і там дамку одразу беруть.",
     "Чёрная простая оставляет своей дамке только одно поле для остановки, и там дамку сразу берут."],
  "Turkish strike": ["Турецький удар", "Турецкий удар"],
  "Pieces already taken stay on the board until the move ends, and they stop the black king.":
    ["Побиті шашки стоять на дошці до кінця ходу й зупиняють чорну дамку.",
     "Побитые шашки стоят на доске до конца хода и останавливают чёрную дамку."],
  "Arch": ["Арка", "Арка"],
  "While a black king has to go on capturing, White makes a free move.":
    ["Поки чорна дамка мусить бити далі, білі роблять вільний хід.",
     "Пока чёрная дамка обязана бить дальше, белые делают свободный ход."],
  "Stopped at the last step": ["За крок до дамки", "В шаге от дамки"],
  "The strike takes a man that was one step away from becoming a king.":
    ["Удар бере шашку, якій до дамки залишався один крок.",
     "Удар берёт шашку, которой до дамки оставался один шаг."],
  "Walled-in king": ["Замурована дамка", "Замурованная дамка"],
  "At the end a black king stands on the board and cannot move.":
    ["Наприкінці чорна дамка стоїть на дошці й не має ходу.",
     "В конце чёрная дамка стоит на доске и не имеет хода."],
  "White’s own king": ["Біла дамка", "Белая дамка"],
  "New king": ["Прохід у дамки", "Проход в дамки"],
  "A white man reaches the last row and becomes a king.":
    ["Біла проста доходить до останнього ряду й стає дамкою.",
     "Белая простая доходит до последнего ряда и становится дамкой."],
  "King in mid-capture": ["Дамка під час взяття", "Превращение в дамку при взятии"],
  "A man becomes a king in the middle of a capture and goes on as a king.":
    ["Проста стає дамкою посеред взяття й далі б’є як дамка.",
     "Простая становится дамкой посреди взятия и дальше бьёт как дамка."],
  "King given": ["Жертва дамки", "Жертва дамки"],
  "White gives up a king.":
    ["Білі віддають дамку.",
     "Белые отдают дамку."],
  "King as bait": ["Дамка-приманка", "Дамка-приманка"],
  "A white king offers itself by a quiet move.":
    ["Біла дамка сама стає під удар тихим ходом.",
     "Белая дамка сама встаёт под удар тихим ходом."],
  "Phoenix": ["Фенікс", "Феникс"],
  "A white king is taken, and later another man becomes a king.":
    ["Білу дамку беруть, а згодом інша проста стає дамкою.",
     "Белую дамку берут, а позже другая простая становится дамкой."],
  "Two men crowned": ["Дві нові дамки", "Две новые дамки"],
  "Two white men become kings.":
    ["Дві білі прості стають дамками.",
     "Две белые простые становятся дамками."],
  "Three men crowned": ["Три нові дамки", "Три новые дамки"],
  "Three white men or more become kings.":
    ["Три білі прості або більше стають дамками.",
     "Три белые простые или больше становятся дамками."],
  "Which capture, and when": ["Яке взяття й коли", "Какое взятие и когда"],
  "Smaller capture": ["Менше взяття", "Меньшее взятие"],
  "White could take more pieces, but the smaller capture is right.":
    ["Білі могли б побити більше шашок, але правильне менше взяття.",
     "Белые могли бы побить больше шашек, но правильное взятие — меньшее."],
  "Exact landing": ["Точна зупинка", "Точная остановка"],
  "The capture could end on several squares, and only one is right.":
    ["Взяття може закінчитися на різних полях, і правильне лише одне.",
     "Взятие может закончиться на разных полях, и правильное только одно."],
  "Not yet": ["Ще рано", "Ещё рано"],
  "A piece could capture now; another one moves first, and then it takes more.":
    ["Шашка могла б бити вже зараз, але спершу ходить інша, і тоді вона бере більше.",
     "Шашка могла бы бить уже сейчас, но сначала ходит другая, и тогда она берёт больше."],
  "Capture in between": ["Проміжне взяття", "Промежуточное взятие"],
  "White captures once before the big strike.":
    ["Перед великим ударом білі роблять ще одне взяття.",
     "Перед большим ударом белые делают ещё одно взятие."],
  "Two strikes": ["Два удари", "Два удара"],
  "White makes two captures of three pieces or more.":
    ["Білі двічі б’ють по три шашки або більше.",
     "Белые дважды бьют по три шашки или больше."],
  "One piece strikes twice": ["Два удари однією шашкою", "Два удара одной шашкой"],
  "The same white piece captures in two moves running.":
    ["Та сама біла шашка б’є два ходи поспіль.",
     "Одна и та же белая шашка бьёт два хода подряд."],
  "Rebound": ["Рикошет", "Рикошет"],
  "White captures, Black takes back, and the next white strike takes that piece too.":
    ["Білі б’ють, чорні беруть у відповідь, а наступний удар білих бере й цю шашку.",
     "Белые бьют, чёрные берут в ответ, а следующий удар белых берёт и эту шашку."],
  "Leading Black about": ["Водити чорну шашку", "Водить чёрную шашку"],
  "Recall": ["Повернення шашки", "Возврат шашки"],
  "A black man captures one way and then has to capture back the other way.":
    ["Чорна проста б’є в один бік, а потім мусить бити назад.",
     "Чёрная простая бьёт в одну сторону, а потом вынуждена бить обратно."],
  "There and back": ["Туди й назад", "Туда и обратно"],
  "A black piece captures and comes back to where it was.":
    ["Чорна шашка б’є й повертається туди, де була.",
     "Чёрная шашка бьёт и возвращается туда, где была."],
  "Walk": ["Прогулянка", "Прогулка"],
  "One black piece is led across the board by three captures running.":
    ["Одну чорну шашку ведуть дошкою трьома взяттями поспіль.",
     "Одну чёрную шашку ведут по доске тремя взятиями подряд."],
  "Bridge": ["Місток", "Мостик"],
  "A black man captures backwards and lands in front of the white man that begins with it.":
    ["Чорна проста б’є назад і стає перед білою, яка починає удар саме з неї.",
     "Чёрная простая бьёт назад и встаёт перед белой, которая начинает удар именно с неё."],
  "Open hatch": ["Відкритий люк", "Открытый люк"],
  "White steps aside, and Black has to capture over the empty square.":
    ["Біла шашка відходить, і чорні мусять бити через порожнє поле.",
     "Белая шашка отходит, и чёрные вынуждены бить через пустое поле."],
  "Line opened to a king": ["Відкриття лінії для дамки", "Открытие линии для дамки"],
  "White steps aside and opens a line on which a black king has to capture.":
    ["Біла шашка відходить і відкриває лінію, на якій чорна дамка мусить бити.",
     "Белая шашка отходит и открывает линию, на которой чёрная дамка вынуждена бить."],
  "Heel strike": ["Удар п’ятою", "Удар пяткой"],
  "A white man captures backwards, and Black has to capture over the square it left.":
    ["Біла проста б’є назад, і чорні мусять бити через поле, яке вона залишила.",
     "Белая простая бьёт назад, и чёрные вынуждены бить через поле, которое она оставила."],
  "Hole left by a gift": ["Діра після жертви", "Дыра после жертвы"],
  "Black takes a piece, and the next black capture goes over the hole.":
    ["Чорні беруть шашку, і наступне їхнє взяття йде через порожнє місце.",
     "Чёрные берут шашку, и следующее их взятие идёт через пустое место."],
  "Big gift": ["Велика жертва", "Большая жертва"],
  "White lets Black take three pieces or more at once.":
    ["Білі дають чорним побити три шашки або більше за один хід.",
     "Белые дают чёрным побить три шашки или больше за один ход."],
  "Long row of gifts": ["Довгий ряд жертв", "Длинный ряд жертв"],
  "White gives something away five moves running, or more.":
    ["Білі віддають шашки п’ять ходів поспіль або більше.",
     "Белые отдают шашки пять ходов подряд или больше."],
  "Two takers": ["Б’є одна з двох", "Бьёт одна из двух"],
  "Two black pieces can take what White offers, and either way White wins.":
    ["Жертву можуть побити дві чорні шашки, і білі виграють в обох випадках.",
     "Жертву могут побить две чёрные шашки, и белые выигрывают в обоих случаях."],
  "Either way": ["Бій на вибір", "Бой на выбор"],
  "One black piece can capture in two different ways, and both lose.":
    ["Чорна шашка може бити двома різними шляхами, і обидва програють.",
     "Чёрная шашка может бить двумя разными путями, и оба проигрывают."],
  "The way of the strike": ["Шлях удару", "Путь удара"],
  "Big strike": ["Великий удар", "Большой удар"],
  "The strike takes five pieces or more.":
    ["Удар бере п’ять шашок або більше.",
     "Удар берёт пять шашек или больше."],
  "Loop": ["Петля", "Петля"],
  "The strike crosses its own way.":
    ["Удар перетинає власний шлях.",
     "Удар пересекает собственный путь."],
  "Circle": ["Круговий удар", "Круговой удар"],
  "The strike ends where it began.":
    ["Удар закінчується там, де почався.",
     "Удар заканчивается там, где начался."],
  "Stairs": ["Сходи", "Лестница"],
  "The strike turns after every piece, like a staircase.":
    ["Удар змінює напрямок після кожної шашки, наче сходи.",
     "Удар поворачивает после каждой шашки, как лестница."],
  "Arrow": ["Стріла", "Стрела"],
  "A man takes three pieces or more in one straight line.":
    ["Проста бере три шашки або більше по прямій.",
     "Простая берёт три шашки или больше по прямой."],
  "Backwards": ["Удар назад", "Удар назад"],
  "A man takes two pieces or more, all of them backwards.":
    ["Проста бере дві шашки або більше, і всі назад.",
     "Простая берёт две шашки или больше, и все назад."],
  "How it ends": ["Як це закінчується", "Чем всё кончается"],
  "Lock": ["Замикання", "Запирание"],
  "Black still has pieces, but none of them can move.":
    ["У чорних ще є шашки, але жодна не має ходу.",
     "У чёрных ещё есть шашки, но ни у одной нет хода."],
  "Own jailer": ["Сам собі сторож", "Сам себе сторож"],
  "A black piece that had to capture stands in the way of another one at the end.":
    ["Чорна шашка, яка мусила бити, наприкінці перекриває дорогу іншій.",
     "Чёрная шашка, которой пришлось бить, в конце перекрывает дорогу другой."],
  "Zugzwang": ["Цугцванг", "Цугцванг"],
  "Black must move, and every move loses. If Black could pass, White would not win.":
    ["Чорні мусять ходити, і кожен хід програє. Якби вони могли пропустити хід, білі не виграли б.",
     "Чёрные обязаны ходить, и любой ход проигрывает. Если бы они могли пропустить ход, белые не выиграли бы."],
  "Zugzwang finish": ["Цугцванг наприкінці", "Цугцванг в конце"],
  "At the end Black must move, and after every move White captures.":
    ["Наприкінці чорні мусять ходити, і після кожного ходу білі б’ють.",
     "В конце чёрные обязаны ходить, и после любого хода белые бьют."],
  "One against one": ["Один на один", "Один на один"],
  "One piece each at the end: Black must move and is taken.":
    ["Наприкінці в кожного по одній шашці: чорні мусять ходити, і їх б’ють.",
     "В конце у каждого по одной шашке: чёрные обязаны ходить, и их бьют."],
  "King hunt": ["Полювання дамкою", "Охота дамкой"],
  "After the strike a white king still needs two quiet moves or more to catch the rest.":
    ["Після удару білій дамці потрібні ще два тихі ходи або більше, щоб спіймати решту.",
     "После удара белой дамке нужны ещё два тихих хода или больше, чтобы поймать остальных."],
  "Return fire": ["Удар у відповідь", "Ответный удар"],
  "Black answers the strike by taking two pieces or with a new king, and still loses.":
    ["Чорні відповідають на удар взяттям двох шашок або новою дамкою, та все одно програють.",
     "Чёрные отвечают на удар взятием двух шашек или новой дамкой и всё равно проигрывают."],
  "All but one given": ["Віддано всі, крім однієї", "Отданы все, кроме одной"],
  "White started with four pieces or more, and only one is left.":
    ["У білих було чотири шашки або більше, а залишилася одна.",
     "У белых было четыре шашки или больше, а осталась одна."],
});
