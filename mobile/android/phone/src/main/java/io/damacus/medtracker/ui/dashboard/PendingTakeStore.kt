package io.damacus.medtracker.ui.dashboard

import io.damacus.medtracker.data.SessionOwner
import io.damacus.medtracker.data.model.MedicationTakeDto
import java.io.File
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json

class PendingTakeStore(private val file: File? = null, private val io: kotlinx.coroutines.CoroutineDispatcher = Dispatchers.IO) {
    @Serializable
    private data class Entry(val owner: SessionOwner, val take: UnconfirmedTake)
    private var memory = emptyList<Entry>()

    private fun read(): List<Entry> = when {
        file == null -> memory
        Files.notExists(file.toPath()) -> emptyList()
        else -> Json.decodeFromString(file.readText())
    }

    private fun write(rows: List<Entry>) {
        if (file == null) {
            memory = rows
            return
        }
        val temp = File(file.parentFile, file.name + ".new")
        temp.outputStream().use {
            it.write(Json.encodeToString(rows).toByteArray())
            it.fd.sync()
        }
        Files.move(temp.toPath(), file.toPath(), StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING)
    }

    private suspend fun <T> access(operation: () -> T): T {
        if (file == null) return operation()
        return withContext(io) { synchronized(PendingTakeStore::class.java) { operation() } }
    }

    internal suspend fun reserve(owner: SessionOwner, take: UnconfirmedTake): Boolean = access {
        val rows = read()
        val prior = rows.firstOrNull { it.owner == owner && it.take.assignment.key == take.assignment.key }
        if (prior == null) write(rows + Entry(owner, take))
        prior == null || prior.take.request == take.request
    }

    internal suspend fun reconcile(
        owner: SessionOwner,
        history: List<MedicationTakeDto> = emptyList(),
        completed: String? = null
    ): Map<Long, UnconfirmedTake> = access {
        val rows = read()
        val retained = rows.filterNot { entry ->
            val take = entry.take
            entry.owner == owner && (take.request.clientUuid == completed ||
                history.any { it.clientUuid == take.request.clientUuid && take.assignment.matches(it) })
        }
        if (rows.size != retained.size) write(retained)
        retained.filter { it.owner == owner }.associate { it.take.assignment.key to it.take }
    }
}
