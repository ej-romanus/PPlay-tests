//! What the ten languages besides English say in a question, in the form of wish_lists.rs and on top of what stands there. The meanings
//! are those of `Meaning`, together with those of a description.

use super::WishWords;
use pplay_base::AppLanguage;
use std::sync::LazyLock;

impl WishWords {
    /// The viewer's own language first, as in `in_use`.
    pub fn questions_in_use() -> Vec<&'static WishWords> { WishWords::first(AppLanguage::code(), AppLanguage::preferred(), WishWords::questions) }

    /// Each list is read when it is first needed.
    pub fn questions(code: &str) -> Option<&'static WishWords> {
        Some(match code.get(..2)? {
            "es" => WishWords::in_spanish(),
            "pt" => WishWords::in_portuguese(),
            "fr" => WishWords::in_french(),
            "de" => WishWords::in_german(),
            "it" => WishWords::in_italian(),
            "ru" => WishWords::in_russian(),
            "tr" => WishWords::in_turkish(),
            "ja" => WishWords::in_japanese(),
            "ko" => WishWords::in_korean(),
            "zh" => WishWords::in_chinese(),
            _ => return None,
        })
    }

    fn in_spanish() -> &'static WishWords {
        static LIST: LazyLock<WishWords> = LazyLock::new(|| WishWords::before("
        high = mas alt^, mayor(|es), maxim^
        low = mas baj^, menor(|es), minim^
        best = favorit^, preferid^, mas (valorad^|querid^|aclamad^), mejor(|es) (puntuad^|calificad^)
        worst = peor(|es), peor(|es) (valorad^|puntuad^|calificad^), menos valorad^
        longest = mas larg^, que mas dur(a|an), de mayor duracion
        shortest = mas cort^, que menos dur(a|an), de menor duracion
        newest = mas nuev^, mas reciente(|s), ultim^
        oldest = mas antigu^, mas viej^
        mostPopular = mas popular(|es), mas famos^, mas vist^, mas conocid^
        oscars = mas oscar(|s|es), mas premios oscar, mas premiad^, mas galardonad^, mas premios
        emmys = mas emmy(|s), mas premios emmy
        money = mas taquiller^, mayor recaudacion, mas recaud(o|aron), mas dinero, mayor taquilla
        ranked = ordenad^ por (nota|puntuacion|valoracion), de mejor a peor, de la mejor a la peor, clasificacion, ranking
        inOrder = en orden, por orden, en orden cronologico, por orden cronologico, ordenad^ por (fecha|año)
        score = nota(|s), puntuacion(|es), valoracion(|es), valorad^, calificacion(|es), calificad^, puntuad^
        count = top #
        count & best = # mejores, (las|los) # mejores
        critics = critica, critic^
        audience = publico, espectadores
        thisYear = de este año, este año, del año
        lastYear = del año pasado, el año pasado, año pasado
        filler = cual, cuales, que, dime, dame, muestrame, enseñame, segun, hay, existe(|n), historia, todos los tiempos, jamas, nunca, hech^, mundo, tiene(|n), tenga(|n), gan(o|aron), ganador^, ha(|n), sido, lista(|s), usuarios, le, se, su, parece, cree, todas, todos, mi, con
        ", WishWords::spanish()));
        &LIST
    }

    fn in_portuguese() -> &'static WishWords {
        static LIST: LazyLock<WishWords> = LazyLock::new(|| WishWords::before("
        high = mais alt^, maior(|es), maxim^
        low = mais baix^, menor(|es), minim^
        best = favorit^, preferid^, mais bem (avaliad^|classificad^|cotad^), mais (aclamad^|querid^)
        worst = pior(|es), pior(|es) (avaliad^|classificad^), mais mal avaliad^
        longest = mais long^, mais comprid^, de maior duracao
        shortest = mais curt^, de menor duracao
        newest = mais nov^, mais recente(|s), ultim^
        oldest = mais antig^, mais velh^
        mostPopular = mais popular(|es), mais famos^, mais vist^, mais assistid^, mais conhecid^
        oscars = mais oscar(|s|es), mais premios oscar, mais premiad^, mais premios
        emmys = mais emmy(|s), mais premios emmy
        money = maior(|es) (bilheteria|bilheterias|bilheteira), mais lucrativ^, mais dinheiro, mais arrecad(ou|aram)
        ranked = ordenad^ por (nota|avaliacao), do melhor ao pior, da melhor a pior, classificacao, ranking
        inOrder = em ordem, por ordem, em ordem cronologica, por ordem cronologica, em ordem de lancamento
        score = nota(|s), avaliacao, avaliacoes, avaliad^, pontuacao, pontuacoes, classificad^
        count = top #
        count & best = # melhores, (os|as) # melhores
        critics = critica, critic^
        audience = publico, espectadores
        thisYear = deste ano, este ano, do ano
        lastYear = do ano passado, ano passado
        filler = qual, quais, me, diga, mostre, segundo, conforme, ha, existe(|m), historia, todos os tempos, ja, feit^, mundo, tem, tenha(|m), ganhou, ganharam, foi, foram, lista(|s), usuarios, pelo, pela, pelos, pelas, ao, seu, todos, todas, no, na, com
        ", WishWords::portuguese()));
        &LIST
    }

    fn in_french() -> &'static WishWords {
        static LIST: LazyLock<WishWords> = LazyLock::new(|| WishWords::before("
        high = plus haut^, plus eleve^, meilleure note, meilleures notes, meilleur score
        low = plus bas(|se|ses), plus faible(|s)
        best = prefere^, favori(|s|te|tes), mieux note^, plus acclame^, plus aime^
        worst = pire(|s), plus mauvais^, moins bien note^, plus mal note^
        longest = plus long(|s|ue|ues)
        shortest = plus court^
        newest = plus recent^, plus nouve(au|aux|lle|lles), dernier(|s), derniere(|s)
        oldest = plus ancien(|s|ne|nes), plus vieux, plus vieille(|s)
        mostPopular = plus populaire(|s), plus celebre(|s), plus connu^, plus vu^, plus regarde^
        oscars = plus d oscar(|s), plus oscarise^, plus recompense^, plus prime^, plus de recompenses, plus de prix
        emmys = plus d emmy(|s), plus d emmy awards
        money = plus rentable(|s), plus gros (succes|box office), plus grand succes au box office, plus de recettes, plus d argent, plus gros succes commercia(l|ux)
        ranked = classe^, classement, du meilleur au pire, de la meilleure a la pire, classe^ par (note|notes)
        inOrder = dans l ordre, par ordre chronologique, dans l ordre chronologique, dans l ordre de sortie, par date, par date de sortie
        score = note(|s), score(|s), evaluation(|s), note^
        count = top #
        count & best = # meilleur^, les # meilleur^
        critics = critique(|s), presse
        audience = public, spectateurs
        thisYear = de cette annee, cette annee, de l annee
        lastYear = de l annee derniere, de l an dernier, l annee derniere, l an dernier
        filler = quel(|s|le|les), selon, d apres, donne moi, montre moi, il, y, a, ont, eu, jamais, tous les temps, histoire, de l histoire, du cinema, monde, fait^, realise^, sorti^, gagne, remporte, obtenu, liste(|s), utilisateurs, son, sa, ses, ce, c, s, n, tout, tous, toutes, ayant, avoir, avec, le, la, les
        ", WishWords::french()));
        &LIST
    }

    fn in_german() -> &'static WishWords {
        static LIST: LazyLock<WishWords> = LazyLock::new(|| WishWords::before("
        high = hochst^, hochste^
        low = niedrigst^, tiefst^
        best = lieblingsfilme, lieblingsserien, beliebtest^ bei kritikern, hochstbewertet^, hochst bewertet^, am hochsten bewertet^, am besten bewertet^, bestbewertet^, bestbenotet^
        best & films! = lieblingsfilm
        worst = schlechtest^, schlechteste^, mies^, miesest^, am schlechtesten bewertet^, schlechtest bewertet^, niedrigst bewertet^
        longest = langst^, langste^
        shortest = kurzest^, kurzeste^
        newest = neuest^, neueste^, neuste^, aktuellst^, letzt^, jungst^, jungste^
        oldest = altest^, alteste^
        mostPopular = beliebtest^, bekanntest^, beruhmtest^, popularst^, meistgesehen^, erfolgreichst^
        oscars = meisten oscars, meisten oscar gewinne, meisten academy awards, meisten preise(|n), meisten auszeichnungen
        emmys = meisten emmys
        money = kommerziell erfolgreichst^, hochst^ einspielergebnis(|se|sen), meisten geld, umsatzstarkst^, hochst^ einnahmen
        ranked = rangliste, ranking, sortiert nach bewertung, nach bewertung, geordnet nach bewertung, vom besten zum schlechtesten
        inOrder = in reihenfolge, der reihe nach, chronologisch, in chronologischer reihenfolge, nach erscheinungsjahr, nach erscheinungsdatum
        score = bewertung(|en), wertung(|en), bewertet^, note(|n), benotet^, punktzahl, score, scores
        count = top #
        count & best = # besten, (die|der) # besten
        critics = kritiker(|n), kritik, presse
        audience = publikum, zuschauer(|n), publikums
        thisYear = dieses jahr, dieses jahres, aus diesem jahr, in diesem jahr, des jahres
        lastYear = letztes jahr, letzten jahres, aus dem letzten jahr, vom letzten jahr, letzten jahr
        filler = welch(|e|er|es|en|em), laut, nach, gemass, gibt, es, hat, haben, je, jemals, aller, zeiten, aller zeiten, welt, der welt, gedreht, gemacht, gewonnen, gewann, wurde(|n), liste(|n), nutzer(|n), was, zeig mir, nenne, nenn, sag, dem, den, die, der, das, mit, von
        ", WishWords::german()));
        &LIST
    }

    fn in_italian() -> &'static WishWords {
        static LIST: LazyLock<WishWords> = LazyLock::new(|| WishWords::before("
        high = piu alt^, maggior(|e|i), massim^
        low = piu bass^, minor(|e|i), minim^
        best = preferit^, piu (apprezzat^|amat^|acclamat^), meglio (valutat^|recensit^), miglior(|i) valutat^
        worst = peggior(|e|i), peggio (valutat^|recensit^)
        longest = piu lung^, piu lungh(i|e), che dura(|no) di piu
        shortest = piu cort^, piu brev(e|i)
        newest = piu nuov^, piu recent(e|i), ultim^
        oldest = piu vecch(io|ia|i|ie), piu antic(o|a|hi|he)
        mostPopular = piu popolar(e|i), piu famos^, piu vist^, piu conosciut^
        oscars = piu oscar, piu premi oscar, piu premiat^, piu premi
        emmys = piu emmy, piu premi emmy
        money = maggior(|e|i) incass(o|i), piu redditiz^, campion(e|i) d incassi, che ha(|nno) incassato di piu, piu soldi
        ranked = classifica, in classifica, ordinat^ per (voto|valutazione), dal migliore al peggiore, dalla migliore alla peggiore, ranking
        inOrder = in ordine, in ordine cronologico, in ordine di uscita, per data
        score = vot(o|i), punteggi(o|), valutazion(e|i), valutat^
        count = top #
        count & best = # miglior(i|), (i|le) # miglior(i|)
        critics = critica, critic(i|o)
        audience = pubblico, spettatori
        thisYear = di quest anno, quest anno, dell anno
        lastYear = dell anno scorso, l anno scorso, dello scorso anno, lo scorso anno
        filler = qual, quale, quali, quali sono, secondo, dimmi, dammi, mostrami, c, e, ha, hanno, mai, tutti i tempi, storia, della storia, mondo, fatt^, girat^, realizzat^, vinto, avuto, list(a|e), utenti, suo, sua, cui, si, con
        ", WishWords::italian()));
        &LIST
    }

    fn in_russian() -> &'static WishWords {
        static LIST: LazyLock<WishWords> = LazyLock::new(|| WishWords::before("
        high = самый высокий, самым высоким, самая высокая, самой высокой, высш^, наивысш^, высоким, высокий, высокого
        low = самый низкий, самым низким, самая низкая, самой низкой, низш^, низким
        best = любим^, самые лучшие, самый лучший, самых лучших, самых любимых
        worst = худш^, самый плохой, самые плохие, самых плохих, самые худшие, самый худший, плох^
        longest = самый длинный, самые длинные, самых длинных, самый долгий, самые долгие, длиннейш^
        shortest = самый короткий, самые короткие, самых коротких, кратчайш^
        newest = самый новый, самые новые, самых новых, новейш^, последн^, самый свежий, самые свежие
        oldest = самый старый, самые старые, самых старых, старейш^
        mostPopular = самый популярный, самые популярные, самых популярных, самый известный, самые известные, самые знаменитые
        oscars = больше всего оскаров, больше всех оскаров, наибольшим количеством оскаров, самым большим количеством оскаров, наибольшее количество оскаров, самый титулованный, самые титулованные
        emmys = больше всего эмми, больше всех эмми, наибольшим количеством эмми
        money = самый кассовый, самые кассовые, самых кассовых, самые высокие сборы, самым большим сбором, самый прибыльный, самые прибыльные
        ranked = по рейтингу, по оценкам, по оценке, рейтинг лучших, от лучшего к худшему
        inOrder = по порядку, в хронологическом порядке, по дате выхода, по годам, по дате
        score = рейтинг, рейтингом, рейтинга, оценка, оценкой, оценки, оцененн^, баллом
        count = топ #
        count & best = # лучших
        critics = критики, критиков, критикам, критика, мнению критиков
        audience = зрители, зрителей, зрителям, публики
        thisYear = этого года, в этом году, года
        lastYear = прошлого года, в прошлом году
        filler = какой, какая, какое, какие, каких, у, согласно, версии, мнению, есть, был, были, всех времен, за всю историю, в истории, в мире, когда либо, снятый, снятые, список, самый, самая, самое, самые, самых, самым, самой, наиболее, получил, получили, получивший, имеет, оскар, пользователей, это, сайта, с, от
        ", WishWords::russian()));
        &LIST
    }

    fn in_turkish() -> &'static WishWords {
        static LIST: LazyLock<WishWords> = LazyLock::new(|| WishWords::before("
        high = en yuksek
        low = en dusuk
        best = en sevilen, en yuksek puanli, en begenilen, en cok sevilen, favori(|si|leri)
        worst = en kotu, en dusuk puanli, en kotuler
        longest = en uzun
        shortest = en kisa
        newest = en yeni, son, en son
        oldest = en eski
        mostPopular = en populer, en unlu, en cok izlenen, en bilinen, en meshur
        oscars = en cok oscar, en cok oscar alan, en cok oscar kazanan, en fazla oscar, en cok odul, en cok odul alan, en odullu
        emmys = en cok emmy, en cok emmy alan, en cok emmy kazanan
        money = en cok hasilat, en cok hasilat yapan, en cok kazanan, en cok gise yapan, en yuksek hasilatli
        ranked = siralamasi, siralama, puana gore, en iyiden en kotuye
        inOrder = sirayla, sirasiyla, cikis sirasina gore, yil sirasina gore, kronolojik, kronolojik olarak
        score = puan, puani, puanli, puanlar, puanlari, not, notu, derece, skoru
        count = ilk #, top #
        count & best = en iyi #
        critics = elestirmen(|ler|lerin|lere|lerden), elestirmenlere gore
        audience = izleyici(|ler|lerin|lere), seyirci(|ler|lerin|lere)
        thisYear = bu yilin, bu yil, bu senenin, yilin
        lastYear = gecen yilin, gecen yil, gecen senenin
        filler = hangi, hangisi, hangileri, ne, nedir, nelerdir, gore, ye, ya, da, de, ta, te, daki, deki, taki, teki, nin, nun, un, in, dan, den, sahip, olan, var, alan, alan, kazanan, tum zamanlarin, gelmis gecmis, dunyanin, tarihin, simdiye kadar, yapilmis, cekilmis, liste, listesi, bana, goster, kullanicilar, nda, nde, i, e, a
        ", WishWords::turkish()));
        &LIST
    }

    fn in_japanese() -> &'static WishWords {
        static LIST: LazyLock<WishWords> = LazyLock::new(|| WishWords::before("
        high = 一番高い, 最も高い, 高い
        low = 一番低い, 最も低い, 最低, 最低の, 低い
        best = 最高, 最高の, 一番好きな, 最高評価の, 最高評価, 一番評価の高い, 最も評価の高い, 一番高評価の, 人気no1
        worst = 最悪の, 最悪, ワースト, 一番ひどい, 最低評価の, 一番評価の低い, 最も評価の低い, 評価の低い
        longest = 一番長い, 最も長い, 最長の, 最長
        shortest = 一番短い, 最も短い, 最短の, 最短
        newest = 一番新しい, 最も新しい, 最新の, 最新
        oldest = 一番古い, 最も古い, 最古の, 最古
        mostPopular = 一番人気の, 一番人気のある, 最も人気の, 最も人気のある, 一番有名な, 最も有名な, 一番見られている
        oscars = アカデミー賞最多, アカデミー賞最多受賞, アカデミー賞最多受賞の, 最多アカデミー賞, オスカー最多, オスカー最多受賞, オスカー最多受賞の, アカデミー賞を一番多く取った, 一番多くアカデミー賞を取った, 最も多くのアカデミー賞を受賞した, 最多受賞の, 最多受賞
        emmys = エミー賞最多, エミー賞最多受賞, エミー賞最多受賞の
        money = 興行収入一位, 興行収入1位, 興行収入が一番高い, 興行収入が最も高い, 最も興行収入の高い, 一番興行収入の高い, 興行収入トップ, 歴代興行収入, 一番稼いだ, 最も稼いだ
        ranked = ランキング, 評価順, 評価の高い順, 点数順, 順位
        inOrder = 公開順, 年代順, 順番, 公開日順
        score = 評価, 評価の, スコア, 点数, レビュー, 評点, 得点
        count = トップ#, ベスト#, top#, 上位#, #選
        critics = 批評家, 批評家の, 評論家, 評論家の
        audience = 観客, 観客の, 視聴者, 視聴者の
        thisYear = 今年の, 今年
        lastYear = 去年の, 去年, 昨年の, 昨年
        filler = どれ, どの, 何, なに, ですか, は何, 教えて, による, によると, で, での, によれば, 史上, 歴代, 今までで, これまでで, 世界, 世界で, 一番, 最も, 監督, 監督の, 出演, 出演の, 主演の, 主演, 付いた, 本, 位, つけた, 全
        ", WishWords::japanese()));
        &LIST
    }

    fn in_korean() -> &'static WishWords {
        static LIST: LazyLock<WishWords> = LazyLock::new(|| WishWords::before("
        high = 가장 높은, 제일 높은, 최고, 높은
        low = 가장 낮은, 제일 낮은, 최저, 낮은
        best = 최고의, 최고, 가장 좋은, 제일 좋은, 가장 평점 높은, 평점이 가장 높은, 평점 가장 높은, 최고 평점, 가장 좋아하는
        worst = 최악의, 최악, 가장 나쁜, 평점이 가장 낮은, 평점 가장 낮은, 최저 평점
        longest = 가장 긴, 제일 긴, 최장
        shortest = 가장 짧은, 제일 짧은, 최단
        newest = 가장 최근, 가장 최신, 최신, 가장 새로운, 최신작
        oldest = 가장 오래된, 제일 오래된
        mostPopular = 가장 인기 있는, 가장 인기있는, 제일 인기 있는, 가장 유명한, 제일 유명한, 가장 많이 본
        oscars = 아카데미상을 가장 많이 받은, 아카데미상 가장 많이 받은, 오스카를 가장 많이 받은, 오스카 가장 많이 받은, 오스카상을 가장 많이 받은, 아카데미 최다 수상, 오스카 최다 수상, 최다 수상, 상을 가장 많이 받은
        emmys = 에미상을 가장 많이 받은, 에미상 가장 많이 받은, 에미상 최다 수상
        money = 가장 흥행한, 역대 흥행, 흥행 1위, 가장 많이 번, 흥행 순위
        ranked = 순위, 랭킹, 평점순, 평점 순, 평점순으로
        inOrder = 개봉순, 개봉 순, 개봉순으로, 순서대로, 연도순, 연도순으로
        score = 평점, 평점이, 점수, 점수가, 별점, 별점이, 평가, 평가가
        count = 톱 #, top #, 상위 #, 상위 #개
        count & best = 최고의 # , 최고의 #편, 베스트 #
        critics = 평론가, 평론가들, 평론가들이, 비평가, 비평가들이, 평론가가, 평론가 평점
        audience = 관객, 관객들, 관객이, 관객 평점, 시청자, 시청자가
        thisYear = 올해, 올해의
        lastYear = 작년, 작년의, 지난해
        filler = 어떤, 무엇, 뭐, 뭐야, 뭔가요, 무엇인가요, 알려줘, 알려주세요, 보여줘, 기준, 기준으로, 에서, 의, 에, 이, 가, 은, 는, 을, 를, 역대, 세계에서, 지금까지, 중, 중에서, 중에, 감독, 감독의, 감독이, 주연, 주연의, 출연, 출연한, 나온, 받은, 만든, 가장, 제일, 편, 개, 목록
        ", WishWords::korean()));
        &LIST
    }

    fn in_chinese() -> &'static WishWords {
        static LIST: LazyLock<WishWords> = LazyLock::new(|| WishWords::before("
        high = 最高, 最高的, 高
        low = 最低, 最低的, 低
        best = 最好的, 最佳, 最棒的, 评分最高, 评分最高的, 最受好评的, 最受好评, 最喜欢的, 最喜爱的, 口碑最好的
        worst = 最差的, 最差, 最烂的, 最烂, 评分最低, 评分最低的, 最糟糕的
        longest = 最长的, 最长, 时长最长的
        shortest = 最短的, 最短, 时长最短的
        newest = 最新的, 最新, 最近的
        oldest = 最老的, 最早的, 最古老的
        mostPopular = 最受欢迎的, 最受欢迎, 最热门的, 最热门, 最有名的, 最著名的, 最火的
        oscars = 获奥斯卡最多的, 获得奥斯卡最多的, 奥斯卡最多的, 拿奥斯卡最多的, 奥斯卡奖最多的, 获奥斯卡奖最多的, 获奖最多的, 获奖最多
        emmys = 艾美奖最多的, 获艾美奖最多的, 获得艾美奖最多的
        money = 票房最高的, 票房最高, 最卖座的, 最赚钱的, 票房冠军
        ranked = 排名, 排行, 排行榜, 按评分排序, 按评分, 从好到差
        inOrder = 按顺序, 按时间顺序, 按上映时间, 按年份, 按上映顺序
        score = 评分, 分数, 打分, 得分, 口碑
        count = 前#, 前#名, top#, 前#部
        count & best = 最好的#部, 最佳#部, #佳, #部最好的, 十佳
        critics = 影评人, 影评人的, 媒体, 评论家
        audience = 观众, 观众的
        thisYear = 今年的, 今年, 年度
        lastYear = 去年的, 去年
        filler = 哪部, 哪些, 哪个, 哪一部, 是, 什么, 是什么, 有, 有哪些, 请, 告诉我, 给我看, 上, 上的, 在, 里, 中, 根据, 按照, 史上, 有史以来, 历史上, 世界上, 导演, 导演的, 执导的, 主演, 主演的, 演的, 拍的, 部, 名, 最, 了, 过, 吗, 推荐, 所有, 获得, 获
        ", WishWords::chinese()));
        &LIST
    }
}
