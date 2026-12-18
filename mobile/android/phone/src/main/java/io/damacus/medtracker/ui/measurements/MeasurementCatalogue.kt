package io.damacus.medtracker.ui.measurements

import io.damacus.medtracker.data.offline.MeasurementComponent
import io.damacus.medtracker.data.offline.WeightAttributes
import io.damacus.medtracker.data.offline.WeightReading
import java.math.RoundingMode
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.OffsetDateTime
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit

internal data class ReadingField(val code: String, val label: String, val unit: String, val optional: Boolean = false)
internal data class ReadingUnit(val label: String, val fields: List<ReadingField>)
internal data class ContextOption(val wire: String, val label: String)
internal data class ContextField(val key: String, val label: String, val choices: List<ContextOption>, val required: Boolean = false)

private fun unit(label: String, code: String, wire: String, fieldLabel: String = "Value") =
    ReadingUnit(label, listOf(ReadingField(code, fieldLabel, wire)))

private fun context(key: String, label: String, vararg options: String) =
    ContextField(key, label, options.map { ContextOption(it, it.replace('_', ' ').replaceFirstChar(Char::titlecase)) })

internal enum class ReadingKind(
    val wire: String,
    val label: String,
    val units: List<ReadingUnit>,
    val contextFields: List<ContextField> = emptyList()
) {
    WEIGHT("body_weight", "Weight", listOf(
        unit("kg", "mass", "kg"), unit("lb", "mass", "[lb_av]"),
        ReadingUnit("st and lb", listOf(ReadingField("mass", "Stone", "[stone_av]"), ReadingField("pounds", "Pounds", "[lb_av]")))
    )),
    HEIGHT("height", "Height", listOf(
        unit("cm", "height", "cm"),
        ReadingUnit("ft and in", listOf(ReadingField("height", "Feet", "[ft_i]"), ReadingField("inches", "Inches", "[in_i]")))
    )),
    TEMPERATURE("temperature", "Temperature", listOf(unit("°C", "temperature", "Cel"), unit("°F", "temperature", "[degF]")),
        listOf(context("site", "Site", "ear", "oral", "forehead", "axillary", "rectal"))
    ),
    BLOOD_PRESSURE("blood_pressure", "Blood pressure", listOf(ReadingUnit("mmHg", listOf(
        ReadingField("systolic", "Systolic", "mm[Hg]"),
        ReadingField("diastolic", "Diastolic", "mm[Hg]"),
        ReadingField("pulse", "Pulse (bpm)", "/min", optional = true)
    ))), listOf(context("arm", "Arm", "left", "right"), context("posture", "Posture", "seated", "standing", "lying"))),
    PULSE("pulse", "Pulse", listOf(unit("bpm", "pulse", "/min")),
        listOf(context("activity", "Activity", "resting", "standing", "exercising"))),
    OXYGEN("oxygen_saturation", "Oxygen saturation", listOf(unit("%", "oxygen_saturation", "%"))),
    GLUCOSE("blood_glucose", "Blood glucose", listOf(unit("mmol/L", "blood_glucose", "mmol/L"), unit("mg/dL", "blood_glucose", "mg/dL")),
        listOf(context("meal_context", "Meal context", "fasting", "before_meal", "after_meal"))),
    PAIN("pain", "Pain", listOf(unit("0–10", "pain", "1", "Score")), listOf(ContextField("body_location", "Body location", emptyList()))),
    BODY("body_measurement", "Body measurements", listOf(unit("cm", "circumference", "cm"), unit("in", "circumference", "[in_i]")),
        listOf(ContextField("body_location", "Body location", emptyList(), required = true), context("side", "Side", "left", "right")));

    fun unitOf(reading: WeightReading) = units.indexOfFirst { unit ->
        unit.fields.filterNot { it.optional }.all { field -> reading.components.any { it.code == field.code && it.unit == field.unit } }
    }.coerceAtLeast(0)
}

internal val standardBodyLocations = listOf("Waist", "Hips", "Chest", "Upper arm", "Thigh", "Calf", "Neck")

internal data class ObservationTime(
    val date: String,
    val time: String,
    val zone: String,
    val offset: String? = null
) {
    private fun local() = LocalDateTime.parse("${date}T$time")
    fun offsets(): List<String> = runCatching {
        ZoneId.of(zone.trim()).rules.getValidOffsets(local()).map { it.id }
    }.getOrDefault(emptyList())

    fun asOffsetDateTime(): OffsetDateTime? = runCatching {
        val local = local()
        val offsets = ZoneId.of(zone.trim()).rules.getValidOffsets(local)
        val chosen = offsets.firstOrNull { it.id == offset } ?: offsets.single()
        local.atOffset(chosen)
    }.getOrNull()

    companion object {
        fun now(zone: ZoneId): ObservationTime {
            val now = ZonedDateTime.now(zone).truncatedTo(ChronoUnit.SECONDS)
            return ObservationTime(now.toLocalDate().toString(), now.toLocalTime().format(DateTimeFormatter.ISO_LOCAL_TIME), zone.id, now.offset.id)
        }

        fun from(reading: WeightReading): ObservationTime {
            val recorded = OffsetDateTime.parse(reading.observedAt)
            return ObservationTime(recorded.toLocalDate().toString(), recorded.toLocalTime().format(DateTimeFormatter.ISO_LOCAL_TIME),
                reading.timeZone, recorded.offset.id)
        }
    }
}

internal data class ReadingDraft(
    val kind: ReadingKind,
    val unit: Int,
    val observed: ObservationTime,
    val values: Map<String, String> = emptyMap(),
    val context: Map<String, String> = emptyMap(),
    val note: String = ""
) {
    fun validate(): Result<WeightAttributes> = runCatching {
        val observedAt = requireNotNull(observed.asOffsetDateTime()) { "Check the observation date, time, time zone and offset." }
        require(observedAt.toLocalDate() <= LocalDate.now(ZoneId.of(observed.zone.trim()))) {
            "Choose today or an earlier observation date."
        }
        require(observed.zone.trim() in ZoneId.getAvailableZoneIds()) { "Enter a named time zone." }
        val fields = kind.units[unit].fields
        val components = fields.mapNotNull { field ->
            val input = values[field.code].orEmpty().trim().replace(',', '.')
            if (input.isEmpty() && field.optional) return@mapNotNull null
            require(input.matches(decimalInput) && input.count { it in '0'..'9' } <= 16) { "Enter a number for ${field.label.lowercase()}." }
            val amount = input.toBigDecimal()
            when {
                kind == ReadingKind.PAIN -> require(amount >= 0.toBigDecimal() && amount <= 10.toBigDecimal()) { "Enter a pain score from 0 to 10." }
                kind == ReadingKind.OXYGEN -> require(amount >= 0.toBigDecimal() && amount <= 100.toBigDecimal()) { "Enter a percentage from 0 to 100." }
                kind == ReadingKind.TEMPERATURE -> Unit
                fields.size == 2 -> Unit
                else -> require(amount.signum() == 1) { "Enter a positive value for ${field.label.lowercase()}." }
            }
            MeasurementComponent(field.code, input, field.unit)
        }
        if (kind in setOf(ReadingKind.WEIGHT, ReadingKind.HEIGHT) && components.size == 2) {
            val (major, minor) = components.map { it.value.toBigDecimal() }
            val limit = if (kind == ReadingKind.WEIGHT) 14 else 12
            val valid = major.stripTrailingZeros().scale() <= 0 && major.signum() >= 0 &&
                minor.signum() >= 0 && minor < limit.toBigDecimal() && (major + minor).signum() > 0
            require(valid) {
                val majorUnit = if (kind == ReadingKind.WEIGHT) "stone" else "feet"
                val minorUnit = if (kind == ReadingKind.WEIGHT) "pounds" else "inches"
                "Enter whole $majorUnit and fewer than $limit $minorUnit. The total must be greater than zero."
            }
        }
        val details = kind.contextFields.mapNotNull { field ->
            val value = context[field.key].orEmpty().trim()
            if (field.key == "body_location") {
                require(value.codePointCount(0, value.length) <= 80 && value.none(Char::isISOControl)) {
                    "Enter a body location of up to 80 characters."
                }
            }
            require(!field.required || value.isNotEmpty()) { "Enter a body location." }
            require(field.choices.isEmpty() || value.isEmpty() || field.choices.any { it.wire == value }) { "Choose ${field.label.lowercase()}." }
            if (value.isEmpty()) null else field.key to locationCode(field.key, value)
        }.toMap()
        require(note.trim().codePointCount(0, note.trim().length) <= 1000 && '\u0000' !in note) {
            "Enter a note of up to 1,000 characters."
        }
        WeightAttributes(
            observedAt.format(DateTimeFormatter.ISO_OFFSET_DATE_TIME), observed.zone.trim(), components, note.trim().ifEmpty { null },
            kind.wire, details.ifEmpty { null }
        )
    }

    companion object {
        private val decimalInput = Regex("-?[0-9]{1,16}(\\.[0-9]{1,8})?")

        fun from(kind: ReadingKind, reading: WeightReading) = ReadingDraft(
            kind, kind.unitOf(reading), ObservationTime.from(reading), reading.components.associate { it.code to it.value },
            reading.context.orEmpty(), reading.note.orEmpty()
        )
    }
}

private fun locationCode(key: String, value: String) =
    if (key == "body_location") standardBodyLocations.firstOrNull {
        it.equals(value, ignoreCase = true) || it.replace(' ', '_').equals(value, ignoreCase = true)
    }?.lowercase()?.replace(' ', '_') ?: value else value

internal fun String.contextLabel() = replace('_', ' ').replaceFirstChar(Char::titlecase)

internal fun WeightReading.valueLabel(): String {
    val byCode = components.associateBy { it.code }
    if (kind == ReadingKind.BLOOD_PRESSURE.wire) {
        val pair = "${byCode["systolic"]?.value.orEmpty()}/${byCode["diastolic"]?.value.orEmpty()} mmHg"
        return byCode["pulse"]?.let { "$pair · ${it.value} bpm" } ?: pair
    }
    return components.joinToString(" ") { field ->
        val unit = when (field.unit) {
            "[lb_av]" -> "lb"
            "[stone_av]" -> "st"
            "[ft_i]" -> "ft"
            "[in_i]" -> "in"
            "[degF]" -> "°F"
            "Cel" -> "°C"
            "/min" -> "bpm"
            "1" -> "/ 10"
            else -> field.unit
        }
        "${field.value} $unit"
    }
}

internal fun weightCheck(attributes: WeightAttributes, readings: List<WeightReading>, excluding: String?): WeightReading? {
    if (attributes.kind != ReadingKind.WEIGHT.wire) return null
    val observed = OffsetDateTime.parse(attributes.observedAt)
    val time = observed.toInstant()
    val earliest = observed.toLocalDate().minusMonths(1)
    val previous = readings.asSequence().filter {
        val prior = OffsetDateTime.parse(it.observedAt).toInstant()
        it.kind == ReadingKind.WEIGHT.wire && it.portableId != excluding && prior < time &&
            LocalDate.parse(it.localDate) >= earliest
    }.maxByOrNull { OffsetDateTime.parse(it.observedAt).toInstant() } ?: return null
    val kg = previous.normalisedComponents.firstOrNull { it.code == "mass" && it.unit == "kg" }?.value?.toBigDecimalOrNull() ?: return null
    val entered = attributes.components.sumOf {
        val value = it.value.toBigDecimal()
        when (it.unit) {
            "[lb_av]" -> value * "0.45359237".toBigDecimal()
            "[stone_av]" -> value * "6.35029318".toBigDecimal()
            else -> value
        }
    }
    return previous.takeIf { (entered - kg).abs() >= kg.movePointLeft(1) }
}

internal data class BmiReading(val value: String, val weight: WeightReading, val height: WeightReading)

internal fun latestBmi(readings: List<WeightReading>, dateOfBirth: String?): BmiReading? {
    val birth = dateOfBirth?.let { runCatching { LocalDate.parse(it) }.getOrNull() } ?: return null
    fun latest(kind: ReadingKind) = readings.filter { it.kind == kind.wire }
        .maxByOrNull { OffsetDateTime.parse(it.observedAt).toInstant() }
    val weight = latest(ReadingKind.WEIGHT) ?: return null
    if (LocalDate.parse(weight.localDate) < birth.plusYears(18)) return null
    val height = latest(ReadingKind.HEIGHT) ?: return null
    val kg = weight.normalisedComponents.firstOrNull { it.unit == "kg" }?.value?.toBigDecimalOrNull() ?: return null
    val cm = height.normalisedComponents.firstOrNull { it.unit == "cm" }?.value?.toBigDecimalOrNull() ?: return null
    if (kg.signum() <= 0 || cm.signum() <= 0) return null
    val metres = cm.movePointLeft(2)
    return BmiReading(kg.divide(metres * metres, 1, RoundingMode.HALF_UP).toPlainString(), weight, height)
}
