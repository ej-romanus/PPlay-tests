"""Everything that facts.py needs to know about the chosen titles."""
from titles import *

NAMES = names("names-titles", "item", sorted(chosen))
DATES = about("dates", f"?item p:P577 ?s . {NOT_WRONG} ?s psv:P577 ?v . ?v wikibase:timeValue ?date . ?v wikibase:timePrecision ?exact", "?date ?exact ?rank")
STARTS = about("starts", "?item wdt:P580 ?value")
LENGTHS = about("lengths", f"?item p:P2047 ?s . {NOT_WRONG} ?s psv:P2047 ?v . ?v wikibase:quantityAmount ?many . ?v wikibase:quantityUnit ?unit", "?many ?unit ?rank")
COUNTRIES = about("countries", "?item wdt:P495 ?country . OPTIONAL { ?country wdt:P297 ?code }", "?country ?code")
GENRES = about("genres", "{ ?item wdt:P136 ?genre } UNION { ?item wdt:P31 ?genre } ?genre rdfs:label ?value . FILTER(LANG(?value) = \"en\")")
DIRECTORS = about("directors", "?item wdt:P57 ?value")
CREATORS = about("creators", "?item wdt:P170 ?value")
CAST = about("cast", "{ ?item wdt:P161 ?value } UNION { ?item wdt:P725 ?value }")
SEASONS = about("seasons", "?item wdt:P2437 ?value")
MONEY = about("money", f"?item p:P2142 ?s . {NOT_WRONG} ?s psv:P2142 ?v . ?v wikibase:quantityAmount ?value . ?v wikibase:quantityUnit wd:Q4917")
PRIZE = "?s ps:P166 ?prize . ?prize rdfs:label ?name . FILTER(LANG(?name) = \"en\") OPTIONAL { ?s pq:P585 ?date }"
PRIZES = about("prizes", f"?item p:P166 ?s . {NOT_WRONG} {PRIZE}", "?prize ?name ?date")
# An actor's Oscar is often only on the actor's own page, with the film it was for.
for item, prizes in about("prizes-people", f"?s pq:P1686 ?item . {PRIZE}", "?prize ?name ?date").items():
    PRIZES[item] += [prize for prize in prizes if prize not in PRIZES[item]]
