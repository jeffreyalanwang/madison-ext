import type { FiltersState } from "../state/FiltersState";

export function query(
    url: URL,
    { sca, packageNames, sourceAndBinary }: FiltersState,
): URLSearchParams {
    const out = new URLSearchParams();

    out.set("url", url.toString());

    if (sca !== null) {
        for (const selected of sca.suite.selected) {
            out.append("s", selected);
        }
        for (const selected of sca.component.selected) {
            out.append("c", selected);
        }
        for (const selected of sca.architecture.selected) {
            out.append("a", selected);
        }
    }

    for (const selected of packageNames.items()) {
        out.append("package", selected);
    }
    out.set("S", sourceAndBinary.toString());

    return out;
}

export function suggestPackageName(
    url: URL,
    packageNameIndex: number,
    filters: FiltersState,
): URLSearchParams {
    const [otherFilters, packageNameInput] = filters.splicePackageNameAt(packageNameIndex)

    const out = query(url, otherFilters)
    out.set("suggest_field", "package")
    out.set("partial_input", packageNameInput)
    return out
}

function listForUrl(url: URL, field: string) {
    const out = new URLSearchParams();
    out.set("url", url.toString());
    out.set("suggest_field", field)
    out.set("partial_input", "")
    return out
}
export function listSuites(url: URL) {
    return listForUrl(url, "s")
}
export function listComponents(url: URL) {
    return listForUrl(url, "c")
}
export function listArchitectures(url: URL) {
    return listForUrl(url, "a")
}
