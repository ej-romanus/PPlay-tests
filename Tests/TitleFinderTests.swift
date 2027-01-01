import Foundation
import Testing
@testable import PPlay

/// With everything that PPlay ships: 134 ways to type what someone looks for.
struct TitleFinderTests {
    private let finder = TitleFinder()

    private static let asked = """
        incepton#Inception 2010
        intersteler#Interstellar 2014
        harry poter#Harry Potter and the Sorcerer's Stone 2001
        lord of the rigns#The Lord of the Rings: The Fellowship of the Ring 2001
        star wras#Star Wars: Episode IV - A New Hope 1977
        breking bad#Breaking Bad 2008
        game of thornes#Game of Thrones 2011
        stranger thigns#Stranger Things 2016
        pulp ficton#Pulp Fiction 1994
        shawshenk redemption#The Shawshank Redemption 1994
        shawshank redemtion#The Shawshank Redemption 1994
        godfahter#The Godfather 1972
        gladitor#Gladiator 2000
        openheimer#Oppenheimer 2023
        sucession#Succession 2018
        severence#Severance 2022
        the mandolorian#The Mandalorian 2019
        peeky blinders#Peaky Blinders 2013
        spidrman#Spider-Man 2002
        avengrs endgame#Avengers: Endgame 2019
        jurasic park#Jurassic Park 1993
        chernobil#Chernobyl 2019
        jujitsu kaisen#Jujutsu Kaisen 2020
        ratatoullie#Ratatouille 2007
        blade runer 2049#Blade Runner 2049 2017
        lord of rings#The Lord of the Rings: The Fellowship of the Ring 2001
        eternal sunshine#Eternal Sunshine of the Spotless Mind 2004
        flew over cuckoos nest#One Flew Over the Cuckoo's Nest 1975
        raiders lost ark#Raiders of the Lost Ark 1981
        dr strangelove#Dr. Strangelove or: How I Learned to Stop Worrying and Love the Bomb 1964
        potter azkaban#Harry Potter and the Prisoner of Azkaban 2004
        return of the king#The Lord of the Rings: The Return of the King 2003
        empire strikes back#Star Wars: Episode V - The Empire Strikes Back 1980
        endgame#Avengers: Endgame 2019
        the seven#Seven 1995
        a matrix#The Matrix 1999
        office#The Office 2005
        the inception#Inception 2010
        big lebowski the#The Big Lebowski 1998
        rocky 4#Rocky IV 1985
        godfather 2#The Godfather Part II 1974
        godfather part 2#The Godfather Part II 1974
        dune 2#Dune: Part Two 2024
        dune part 2#Dune: Part Two 2024
        star wars episode 4#Star Wars: Episode IV - A New Hope 1977
        star wars 5#Star Wars: Episode V - The Empire Strikes Back 1980
        oceans 11#Ocean's Eleven 2001
        twelve monkeys#12 Monkeys 1996
        terminator two#Terminator 2: Judgment Day 1991
        toy story three#Toy Story 3 2010
        kill bill 2#Kill Bill: Vol. 2 2004
        se7en#Seven 1995
        back to the future 3#Back to the Future Part III 1990
        fast 5#Fast Five 2011
        john wick 4#John Wick: Chapter 4 2023
        alien 2#Aliens 1986
        avatar 2#Avatar: The Way of Water 2022
        harry potter 3#Harry Potter and the Prisoner of Azkaban 2004
        matrix 2#The Matrix Reloaded 2003
        inside out 2#Inside Out 2 2024
        lotr#The Lord of the Rings: The Fellowship of the Ring 2001
        got#Game of Thrones 2011
        himym#How I Met Your Mother 2005
        tbbt#The Big Bang Theory 2007
        aot#Attack on Titan 2013
        jjk#Jujutsu Kaisen 2020
        fmab#Fullmetal Alchemist: Brotherhood 2009
        bcs#Better Call Saul 2015
        atla#Avatar: The Last Airbender 2005
        oitnb#Orange Is the New Black 2013
        2001#2001: A Space Odyssey 1968
        breaking bad s2 e5#Breaking Bad 2008
        severance s02e03#Severance 2022
        the office season 3#The Office 2005
        one piece episode 1015#One Piece 1999
        shingeki no kyojin#Attack on Titan 2013
        kimetsu no yaiba#Demon Slayer: Kimetsu no Yaiba 2019
        sen to chihiro#Spirited Away 2003
        kimi no na wa#Your Name. 2017
        hagane no renkinjutsushi#Fullmetal Alchemist: Brotherhood 2009
        boku no hero academia#My Hero Academia 2016
        千と千尋の神隠し#Spirited Away 2003
        進撃の巨人#Attack on Titan 2013
        mononoke hime#Princess Mononoke 1997
        hunter x hunter#Hunter X Hunter 2011
        amelie#Amélie 2002
        leon the professional#Léon: The Professional 1994
        pokemon#Pokémon 1997
        shogun#Shogun 2024
        wall-e#WALL·E 2008
        wall e#WALL·E 2008
        spiderman no way home#Spider-Man: No Way Home 2021
        no way home spiderman#Spider-Man: No Way Home 2021
        mr robot#Mr. Robot 2015
        dont look up#Don't Look Up 2021
        fast and furious#The Fast and the Furious 2001
        law and order#Law & Order 1990
        law & order#Law & Order 1990
        pride & prejudice#Pride & Prejudice 2005
        rick & morty#Rick and Morty 2013
        rick and morty#Rick and Morty 2013
        lilo and stitch#Lilo & Stitch 2002
        beauty & the beast#Beauty and the Beast 1991
        dune 2021#Dune 2021
        dune 2000#Dune 2000
        the office 2005#The Office 2005
        joker 2019#Joker 2019
        old boy (2003)#Old Boy 2003
        suspiria 2018#Suspiria 2018
        dark#Dark 2017
        heat#Heat 1995
        it#It 2017
        up#Up 2009
        her#Her 2014
        lost#Lost 2004
        friends#Friends 1994
        dune#Dune 2021
        parasite#Parasite 2019
        frozen#Frozen 2013
        avatar#Avatar 2009
        one piece#One Piece 1999
        wednesday#Wednesday 2022
        dexter#Dexter 2006
        star wars#Star Wars: Episode IV - A New Hope 1977
        br#Breaking Bad 2008
        brea#Breaking Bad 2008
        incep#Inception 2010
        game of#Game of Thrones 2011
        str#Stranger Things 2016
        the g#The Godfather 1972
        the dark k#The Dark Knight 2008
        spide#Spider-Man 2002
        night#Nightcrawler 2014
        inters#Interstellar 2014
        """.split(separator: "\n").map { $0.split(separator: "#").map(String.init) }

    private func names(_ text: String) -> [String] { finder.find(text).top.map { "\($0.name) \($0.release?.prefix(4) ?? "")" } }

    @Test func findsWhatIsMeant() {
        var first = 0, near = 0
        for one in Self.asked {
            let names = names(one[0])
            if names.first == one[1] { first += 1 }
            if names.prefix(3).contains(one[1]) { near += 1 }
        }
        #expect(first >= 122 && near >= 127, "\(first) and \(near) of \(Self.asked.count)")
    }

    @Test(arguments: [("br", "Breaking Bad 2008"), ("str", "Stranger Things 2016"), ("stranger", "Stranger Things 2016"), ("the g", "The Godfather 1972"), ("wonder woman 1984", "Wonder Woman 2017"),
                      ("blade runner 2049", "Blade Runner 2049 2017"), ("1917", "1917 2020"), ("2012", "2012 2009"), ("der pate", "The Godfather 1972"), ("крестный отец", "The Godfather 1972"), ("기생충", "Parasite 2019")])
    func hasItAmongTheFirstThree(typed: String, name: String) { #expect(names(typed).prefix(3).contains(name)) }

    @Test(arguments: ["tom hanks", "xyz", "s", "rocky 9", ""]) func findsNothing(typed: String) { #expect(finder.find(typed).isEmpty) }

    @Test func asksTheAddonsForWhatTheyKnow() {
        #expect(finder.find("shingeki no kyojin").asks == "Attack on Titan" && finder.find("breaking bad s2 e5").asks == "breaking bad")
        #expect(finder.find("star wars").asks == "star wars" && finder.find("dune 2021").asks == "dune" && finder.find("blade runner 2049").asks == "blade runner 2049")
    }

    @Test func aSlipIsPutRight() {
        #expect(finder.find("harry poter").meant == ["Harry Potter"] && finder.find("lord of the rigns").meant == ["Lord of the Rings"])
        #expect(finder.find("harry potter").meant.isEmpty)
    }

    @Test func theNamesAreInOrder() {
        let names = SearchNames.shared
        #expect(names.known.count > 1300 && names.known.values.allSatisfy { 0...3 ~= $0 } && names.others.count > 350)
        #expect((Array(names.known.keys) + names.others.keys).allSatisfy { Wikidata.isTitle($0) })
    }
}
