package io.damacus.medtracker.ui.schedule

import io.medtracker.client.models.DoseSlotTimes
import io.medtracker.client.models.Schedule
import io.medtracker.client.models.ScheduleAttributes
import io.medtracker.client.models.ScheduleConfig
import io.medtracker.client.models.ScheduleConfig.DoseSlots
import io.medtracker.client.models.ScheduleTaperStep
import java.time.LocalDate

internal val namedSlots = listOf(DoseSlots.breakfast, DoseSlots.lunch, DoseSlots.tea_time, DoseSlots.bedtime)
internal val DoseSlots.label get() = value.replace('_', ' ').replaceFirstChar { it.uppercase() }
internal fun DoseSlotTimes.values() = listOf(breakfast, lunch, teaTime, bedtime)
private val clock = Regex("([01][0-9]|2[0-3]):[0-5][0-9]")
internal fun validSlotTimes(values: List<String>) = values.size == 4 && values.all { it.isEmpty() || clock.matches(it) }
private fun String.items() = if (isBlank()) emptyList() else split(',').map { it.trim() }
private fun String.date() = runCatching { LocalDate.parse(this) }.getOrNull()
private fun String.positive() = matches(Regex("[0-9]+([.][0-9]+)?")) && toBigDecimalOrNull()?.signum() == 1

internal data class DoseFields(
    val start: String, val end: String, val amount: String, val unit: String,
    val limit: String, val interval: String, val times: String
) {
    fun error(step: Boolean = false, explicit: Boolean = true): String? = when {
        start.date() == null || ((step || end.isNotEmpty()) && (end.date() == null || end < start)) ->
            "Check the dates and use YYYY-MM-DD."
        (!step || amount.isNotEmpty()) && !amount.positive() -> "Enter a positive dose."
        !step && unit.isBlank() -> "Enter a dose unit."
        limit.isNotEmpty() && (limit.toIntOrNull() ?: 0) < 1 -> "Enter a positive whole daily limit."
        !step && interval.isNotEmpty() && (!interval.positive() || runCatching {
            interval.toBigDecimal().intValueExact()
        }.getOrNull() == null) -> "Enter a positive whole number of hours."
        interval.isNotEmpty() && !interval.positive() -> "Enter a positive interval in hours."
        explicit && times.items().any { !clock.matches(it) } -> "Enter times as HH:mm, separated by commas."
        explicit && times.items().distinct().size != times.items().size -> "Each time must be different."
        else -> null
    }

    fun step() = ScheduleTaperStep(
        LocalDate.parse(start), LocalDate.parse(end), amount = amount.ifEmpty { null },
        unit = unit.ifBlank { null }, maxDailyDoses = limit.toIntOrNull(),
        minHoursBetweenDoses = interval.ifEmpty { null }, times = times.items().ifEmpty { null }
    )

    fun summary(timing: String = times) = listOfNotNull(
        "$start – ${end.ifEmpty { "ongoing" }}",
        "${amount.ifBlank { "Default dose" }} $unit".trim(),
        timing.ifBlank { null },
        limit.takeIf { it.isNotEmpty() }?.let { "Up to $it daily" },
        interval.takeIf { it.isNotEmpty() }?.let { "At least $it hours apart" }
    ).joinToString(" · ")
}

data class DoseChoice(val id: Int, val amount: String, val unit: String, val label: String) {
    internal fun matches(dose: DoseFields) = dose.unit == unit &&
        dose.amount.toBigDecimalOrNull()?.compareTo(amount.toBigDecimal()) == 0
}

internal data class ScheduleDraft(
    val kind: String, val dose: DoseFields, val slots: Set<DoseSlots> = emptySet(),
    val steps: List<DoseFields> = emptyList(), val days: String = "", val notes: String = "",
    val option: DoseChoice? = null
) {
    val supportsSlots get() = kind == "daily" || kind == "multiple_daily"

    fun error(original: Schedule? = null): String? {
        dose.error(explicit = slots.isEmpty())?.let { return it }
        if (option != null && !option.matches(dose)) return "Select a matching dosage option."
        if (original?.hasSourceDosageOption == true && option == null &&
            (dose.amount.toBigDecimal().compareTo(original.doseAmount.toBigDecimal()) != 0 || dose.unit != original.doseUnit)
        ) return "Choose a saved dosage option to change this linked dose."
        if ((original?.maxDailyDoses != null && dose.limit.isEmpty()) ||
            (original?.minHoursBetweenDoses != null && dose.interval.isEmpty()) ||
            (original?.endDate != null && dose.end.isEmpty())) return "Keep or replace the existing end date and limits."
        if (slots.isNotEmpty()) {
            if (!supportsSlots || !namedSlots.containsAll(slots)) return "Unsupported named time."
            if (kind == "daily" && slots.size != 1) return "Choose one daily time."
            if (kind == "multiple_daily" && slots.size < 2) return "Choose at least two times."
            if (slots.size > (dose.limit.toIntOrNull() ?: 4)) return "Selected times exceed the daily limit."
        }
        if (kind == "specific_dates" && (days.isBlank() || days.items().any { it.date() == null })) return "Enter dates as YYYY-MM-DD."
        if (kind == "weekly" && days.isBlank()) return "Enter weekdays."
        if (kind == "tapering" && steps.isEmpty() && original?.scheduleConfig?.taperingPlan.isNullOrBlank()) return "Add a taper step."
        steps.forEachIndexed { index, step ->
            step.error(step = true)?.let { return "Step ${index + 1} · $it" }
            if (step.start < dose.start || (dose.end.isNotEmpty() && step.end > dose.end)) return "Keep steps within the schedule dates."
            if (index > 0 && steps[index - 1].end >= step.start) return "Steps must be in order without overlap."
        }
        return null
    }

    fun attributes(config: ScheduleConfig) = ScheduleAttributes(
        sourceDosageOptionId = option?.id?.toString(),
        doseAmount = dose.amount, doseUnit = dose.unit, startDate = LocalDate.parse(dose.start),
        endDate = dose.end.date(), maxDailyDoses = dose.limit.toIntOrNull(),
        minHoursBetweenDoses = dose.interval.ifEmpty { null }, notes = notes,
        scheduleConfig = config.copy(
            doseSlots = slots.ifEmpty { null },
            times = if (slots.isEmpty()) dose.times.items().ifEmpty { null } else null,
            weekdays = if (kind == "weekly") days.items() else config.weekdays,
            dates = if (kind == "specific_dates") days.items().map(LocalDate::parse) else config.dates,
            taperSteps = steps.map { it.step() }.ifEmpty { null }
        )
    )

    fun review() = buildString {
        append(dose.summary(if (slots.isEmpty()) dose.times else namedSlots.filter { it in slots }.joinToString { it.label }))
        option?.let { append("\nDosage option · ${it.label}") }
        if (days.isNotBlank()) append("\n$days")
        steps.forEachIndexed { i, step -> append("\n\nStep ${i + 1}\n${step.summary()}") }
        if (notes.isNotBlank()) append("\n\n$notes")
    }
}

internal fun Schedule.draft() = ScheduleDraft(
    scheduleType.value,
    DoseFields(startDate.toString(), endDate?.toString().orEmpty(), doseAmount, doseUnit,
        maxDailyDoses?.toString().orEmpty(), minHoursBetweenDoses.orEmpty(), scheduleConfig.times.orEmpty().joinToString()),
    scheduleConfig.doseSlots.orEmpty(),
    scheduleConfig.taperSteps.orEmpty().map {
        DoseFields(it.startDate.toString(), it.endDate.toString(), it.amount ?: it.doseAmount.orEmpty(),
            it.unit ?: it.doseUnit.orEmpty(), it.maxDailyDoses?.toString().orEmpty(),
            it.minHoursBetweenDoses.orEmpty(), it.times.orEmpty().joinToString())
    },
    scheduleConfig.weekdays?.joinToString() ?: scheduleConfig.dates.orEmpty().joinToString(),
    notes.orEmpty()
)
