// Writes crates/base/data/formats: how each of PPlay's languages writes dates, numbers, lists and names, in every region there is.
//
//     node scripts/formats.mjs
//
// It asks the library that Foundation uses too (ICU, which Node has inside), with the same wishes as Foundation's own formats, and keeps the patterns.
// Only needed again when a newer ICU says something better, or when dates.rs needs another field. `dates.rs` says what each field is.
import fs from 'node:fs'
import path from 'node:path'

const LANGUAGES = ['en', 'es', 'pt-BR', 'fr', 'de', 'it', 'ru', 'tr', 'ja', 'ko', 'zh-Hans']
const folder = path.join(import.meta.dirname, '../crates/base/data/formats')
const zone = { timeZone: 'UTC' }
const at = (month, day, hour = 0) => new Date(Date.UTC(2027, month, day, hour, 7))
const letters = [...'ABCDEFGHIJKLMNOPQRSTUVWXYZ']
const english = { region: new Intl.DisplayNames('en', { type: 'region', fallback: 'none' }),
    language: new Intl.DisplayNames('en', { type: 'language', fallback: 'none' }) }

const regions = [...letters.flatMap(one => letters.map(other => one + other)).filter(code => english.region.of(code) &&
    !['EU', 'EZ', 'UN', 'QO', 'XA', 'XB', 'ZZ'].includes(code) && Intl.getCanonicalLocales(`en-${code}`)[0] === `en-${code}`), '001', '150', '419']
const small = letters.map(letter => letter.toLowerCase())
const pairs = small.flatMap(one => small.map(other => one + other))
const codes = [...pairs, ...pairs.flatMap(pair => small.map(letter => pair + letter))].filter(code =>
    { try { return english.language.of(code) && Intl.getCanonicalLocales(code)[0] === code } catch { return false } })
// What files call languages that have a short code too.
const long = pairs.flatMap(pair => small.map(letter => pair + letter)).flatMap(code =>
    { try { const known = Intl.getCanonicalLocales(code)[0]; return known !== code && /^[a-z]{2}$/.test(known) ? [[code, known]] : [] } catch { return [] } })

const tabs = list => list.join('\t')
const same = (list, what) => { if (new Set(list).size !== 1) throw new Error(`${what}: ${JSON.stringify(list)}`); return list[0] }

/// The pattern of a date, with {d}, {y}, {w} and {m} or {mm} where something goes, and the names for the last two.
function dated(locale, options) {
    const format = new Intl.DateTimeFormat(locale, { ...zone, ...options })
    const parts = format.formatToParts(at(2, 5))
    const month = date => format.formatToParts(date).find(part => part.type === 'month')?.value
    const months = Array.from({ length: 12 }, (_, number) => month(at(number, 5)))
    const isNumber = /^\d+$/.test(months[0])
    // ICU takes "3月" apart into a number and a word.
    const pattern = parts.map(part => ({ literal: part.value, day: part.value.length > 1 && part.value.startsWith('0') ? '{dd}' : '{d}', year: '{y}',
        weekday: '{w}', month: isNumber ? (months[0].length === 2 ? '{mm}' : '{n}') : '{m}' })[part.type] ?? fail(part, locale)).join('')
    const weekday = date => format.formatToParts(date).find(part => part.type === 'weekday')?.value
    // The third of January 2027 is a Sunday.
    return [pattern, isNumber || !months[0] ? '' : tabs(months), options.weekday ? tabs(Array.from({ length: 7 }, (_, day) => weekday(at(0, 3 + day)))) : '']
}
function fail(part, locale) { throw new Error(`${locale}: ${JSON.stringify(part)}`) }

function time(locale, isLong) {
    const format = new Intl.DateTimeFormat(locale, { ...zone, hour: 'numeric', minute: '2-digit', hour12: isLong })
    const of = hour => format.formatToParts(at(2, 5, hour))
    const text = (hour, type) => of(hour).find(part => part.type === type)?.value
    const first = of(9).map(part => ({ literal: part.value, hour: part.value.length === 2 ? '{hh}' : '{h}', minute: '{mm}',
        dayPeriod: '{a}' })[part.type] ?? fail(part, locale)).join('')
    if (!isLong) return [first.replace(/\{h+\}/, hour => hour.toUpperCase()), '']
    const isZero = text(0, 'hour') === '0' || locale.startsWith('ja')
    for (const hour of [1, 6, 11]) if (text(hour, 'dayPeriod') !== text(9, 'dayPeriod') ||
        text(hour + 12, 'dayPeriod') !== text(21, 'dayPeriod')) throw new Error(`${locale} has more than two parts of a day`)
    return [isZero ? first.replace('{h', '{k') : first, tabs([text(9, 'dayPeriod'), text(21, 'dayPeriod')])]
}

const part = (parts, type) => parts.find(part => part.type === type)?.value ?? ''
/// What stands around a number: "{0} km".
const around = (format, value) => format.formatToParts(value).map(part => ['integer', 'group', 'decimal', 'fraction'].includes(part.type) ? '\0'
    : part.value).join('').replace(/\0+/, '{0}')

function numbers(locale) {
    const plain = new Intl.NumberFormat(locale, { maximumFractionDigits: 6 })
    const parts = plain.formatToParts(-1234567.8), groups = parts.filter(part => part.type === 'integer').map(part => part.value.length)
    const least = [1234, 12345, 123456].findIndex(value => plain.formatToParts(value).some(part => part.type === 'group')) + 1
    return tabs([part(parts, 'decimal'), part(parts, 'group'), groups.at(-1), groups.at(-2), least, part(parts, 'minusSign')])
}

/// For each power of ten from a thousand on: how many digits are left out, and what is around the rest.
function compact(locale) {
    const format = new Intl.NumberFormat(locale, { notation: 'compact', maximumFractionDigits: 1 })
    return tabs(Array.from({ length: 12 }, (_, at) => at + 3).map(power => {
        const left = format.formatToParts(10 ** power).filter(part => part.type === 'integer').map(part => part.value).join('').length
        const words = same([1, 2, 3, 5, 9].map(number => around(format, number * 10 ** power)), `${locale}, 10 to the power of ${power}`)
        return `${power + 1 - left}:${words}`
    }))
}

/// The patterns for two, and for the start, the middle and the end of more.
function listed(locale, type) {
    const format = new Intl.ListFormat(locale, { type, style: 'long' }), names = ['\u0001', '\u0002', '\u0003', '\u0004', '\u0005']
    const between = list => format.formatToParts(list).filter(part => part.type === 'literal').map(part => part.value)
    if (!format.format(names).startsWith(names[0]) || !format.format(names).endsWith(names[4])) throw new Error(`${locale}: a list has something around it`)
    const many = between(names), literal = (count, at) => format.format(names.slice(0, count)).split(names[at])[1].split(names[at + 1])[0]
    if (many.length > 4) throw new Error(locale)
    return tabs([literal(2, 0), literal(5, 0), literal(5, 1), literal(5, 3)])
}

const CATEGORIES = ['one', 'few', 'many', 'other']
/// A pattern for each form that the language has for a number. The last one is the usual one.
function counted(locale, of) {
    const rules = new Intl.PluralRules(locale), found = {}
    for (const number of [1, 0, 2, 3, 5, 7, 11, 21, 100, 1e6]) found[rules.select(number)] ??= of(number)
    found.other ??= of(1.5)
    return tabs(CATEGORIES.map(category => found[category] ?? '').map(text => text === found.other ? '' : text).slice(0, 3).concat(found.other))
}
const unit = (locale, unit, unitDisplay) =>
    { const format = new Intl.NumberFormat(locale, { style: 'unit', unit, unitDisplay }); return counted(locale, number => around(format, number)) }

function relative(locale, unit) {
    const format = new Intl.RelativeTimeFormat(locale, { numeric: 'always', style: 'long' })
    const of = sign => counted(locale, number =>
        { const parts = format.formatToParts(sign * number, unit);
        return parts.map(part => part.type === 'literal' ? part.value : '\0').join('').replace(/\0+/, '{0}') })
    return of(-1) + '\t' + of(1)
}

function fields(locale) {
    const long = dated(locale, { month: 'long', day: 'numeric' })
    const names = new Intl.DisplayNames(locale, { type: 'language', languageDisplay: 'standard' }), region = new Intl.DisplayNames(locale, { type: 'region' })
    const whole = names.of('pt-BR'), language = names.of('pt'), place = region.of('BR')
    return [
        long[0], long[1],
        ...dated(locale, { month: 'long', day: 'numeric', year: 'numeric' }).slice(0, 2),
        ...dated(locale, { month: 'short', day: 'numeric', year: 'numeric' }).slice(0, 2),
        ...dated(locale, { month: 'long', day: 'numeric', weekday: 'long' }),
        ...dated(locale, { month: 'long', year: 'numeric' }).slice(0, 2),
        // The names of months on their own. In Chinese, Japanese and Korean they are numbers with a word behind.
        tabs(Array.from({ length: 12 }, (_, month) => new Intl.DateTimeFormat(locale, { ...zone, month: 'long' }).format(at(month, 5)))),
        dated(locale, { weekday: 'long' })[2], dated(locale, { weekday: 'short' })[2],
        ...time(locale, true), time(locale, false)[0],
        new Intl.DateTimeFormat(locale, { hour: 'numeric' }).resolvedOptions().hourCycle.startsWith('h2') ? '24' : '12',
        String(new Intl.Locale(locale).weekInfo.firstDay % 7 + 1),
        numbers(locale), around(new Intl.NumberFormat(locale, { style: 'percent' }), 0.5), compact(locale),
        listed(locale, 'conjunction'), listed(locale, 'unit'),
        unit(locale, 'hour', 'long'), unit(locale, 'minute', 'long'), unit(locale, 'second', 'long'),
        unit(locale, 'byte', 'long'),
        tabs(['kilobyte', 'megabyte', 'gigabyte', 'terabyte', 'petabyte'].map(name =>
            same([1, 2, 5].map(number => around(new Intl.NumberFormat(locale, { style: 'unit', unit: name, unitDisplay: 'short' }), number)), name))),
        ...['second', 'minute', 'hour', 'day', 'week', 'month', 'year'].map(name => relative(locale, name)),
        whole.replace(language, '{0}').replace(place, '{1}'),
    ]
}

fs.mkdirSync(folder, { recursive: true })
const written = []
/// What ICU itself writes, for one region of each way. The test in dates.rs has to get the same from the patterns.
function examples(locale) {
    const days = [new Date(Date.UTC(2027, 2, 5, 21, 7)), new Date(Date.UTC(2026, 8, 12, 0, 5)), new Date(Date.UTC(2026, 11, 31, 12, 30))]
    const styles = [{ day: 'numeric', month: 'long' }, { day: 'numeric', month: 'long', year: 'numeric' }, { day: 'numeric', month: 'short', year: 'numeric' },
        { weekday: 'long', day: 'numeric', month: 'long' },
        { month: 'long', year: 'numeric' }, { month: 'long' }, { weekday: 'long' }, { weekday: 'short' }]
    const dates = days.flatMap(day => styles.map(style => new Intl.DateTimeFormat(locale, { ...zone, ...style }).format(day)))
    // Japan counts from zero in the afternoon too, which ICU says and Node doesn't.
    const hours = [true, false].flatMap(hour12 =>
        days.map(day => new Intl.DateTimeFormat(locale, { ...zone, hour: 'numeric', minute: '2-digit', hour12 }).format(day)).map(text => hour12 &&
        locale.startsWith('ja') ? text.replace('12:', '0:') : text))
    const roundingMode = 'halfEven', number = options => new Intl.NumberFormat(locale, { maximumFractionDigits: 6, roundingMode, ...options })
    return [...dates, ...hours, ...[0, 950, 1234, 12345, 1234567.891, -1234.5, 0.1234567, -7].map(value => number({}).format(value)),
        ...[0, 0.425, 0.435, 1, 12.5].map(value => number({ style: 'percent', maximumFractionDigits: 0 }).format(value)),
        ...[7.25, 950, 1234, 12345, 999960, 2.94e9, 2.95e9, 12.345e9, 1.5e12, 9.99e5, 45e6].map(value =>
            number({ notation: 'compact', maximumFractionDigits: 1 }).format(value)),
        ...[[1], [1, 2], [1, 2, 3], [1, 2, 3, 4]].map(list =>
            new Intl.ListFormat(locale, { type: 'conjunction', style: 'long' }).format(list.map(number => `A${number}`))),
        new Intl.ListFormat(locale, { type: 'unit', style: 'long' }).format([['hour', 1], ['minute', 2], ['second', 25]].map(([unit, value]) =>
            number({ style: 'unit', unit, unitDisplay: 'long' }).format(value))),
        ...[['day', -3], ['hour', 21], ['year', -1], ['week', 2]].map(([unit, value]) =>
            new Intl.RelativeTimeFormat(locale, { numeric: 'always' }).format(value, unit)),
        new Intl.DisplayNames(locale, { type: 'language', languageDisplay: 'standard' }).of('de-AT')]
}
for (const language of LANGUAGES) {
    const pool = new Map(), rows = new Map()
    const place = text => { if (/[\n]/.test(text)) throw new Error(text); if (!pool.has(text)) pool.set(text, pool.size); return pool.get(text) }
    const row = locale => fields(locale).map(place).join(' ')
    rows.set(row(language), [])
    for (const region of regions) { const key = row(`${language.replace('-BR', '')}-${region}`); rows.set(key, [...rows.get(key) ?? [], region]) }
    for (const regions of rows.values()) written.push([language, regions[0] ?? '',
        ...examples(regions[0] ? `${language.replace('-BR', '')}-${regions[0]}` : language)])
    const lines = [[...rows.values()].map(regions => regions.join(' ')).join('|'), ...rows.keys(), '', ...pool.keys()]
    fs.writeFileSync(path.join(folder, `${language}.txt`), lines.join('\n') + '\n')
    const named = (type, codes) => { const names = new Intl.DisplayNames(language, { type, fallback: 'none', languageDisplay: 'standard' });
        return codes.flatMap(code => names.of(code) ? [`${code}\t${names.of(code)}`] : []) }
    fs.writeFileSync(path.join(folder, `${language}-names.txt`),
        [...named('language', codes), ...named('region', regions.filter(region => region.length === 2)),
        ...named('script', ['Arab', 'Cyrl', 'Hans', 'Hant', 'Latn'])].sort().join('\n') + '\n')
    console.log(language, rows.size, 'ways,', pool.size, 'texts')
}
fs.writeFileSync(path.join(folder, 'own-names.txt'),
    codes.flatMap(code => { const name = new Intl.DisplayNames([code, 'zxx'], { type: 'language', fallback: 'none', languageDisplay: 'standard' });
    return name.resolvedOptions().locale.split('-')[0] === code && name.of(code) ? [`${code}\t${name.of(code)}`] : [] }).sort().join('\n') + '\n')
fs.writeFileSync(path.join(folder, 'long-codes.txt'), long.map(pair => pair.join('\t')).sort().join('\n') + '\n')
fs.mkdirSync(path.join(folder, '../../tests'), { recursive: true })
fs.writeFileSync(path.join(folder, '../../tests/written.tsv'), written.map(tabs).join('\n') + '\n')
