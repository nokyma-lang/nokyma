package org.nokymac.intellij

import com.intellij.execution.configurations.GeneralCommandLine
import com.intellij.openapi.project.Project
import com.redhat.devtools.lsp4ij.LanguageServerFactory
import com.redhat.devtools.lsp4ij.server.OSProcessStreamConnectionProvider
import com.redhat.devtools.lsp4ij.server.StreamConnectionProvider

/**
 * Launches `nokymac lsp` over stdio for all `.nk` files in IntelliJ IDEA / JetBrains IDEs.
 */
class NokymaLspServerFactory : LanguageServerFactory {
    override fun createConnectionProvider(project: Project): StreamConnectionProvider {
        val bin = System.getenv("NOKYMAC_BIN") ?: "nokymac"
        val lang = System.getenv("NOKYMA_LANG") ?: "en"
        val cmd = GeneralCommandLine(bin, "--lang", lang, "lsp")
        project.basePath?.let { cmd.withWorkDirectory(it) }
        return OSProcessStreamConnectionProvider(cmd)
    }
}
