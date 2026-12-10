import { FiltersState, type CollectionCoords } from "../state/FiltersState"
import * as params from "./params"

const ENDPOINT_BASE = new URL("https://madison-ext-web.northcentralus.cloudapp.azure.com/")
const QUERY_ENDPOINT = new URL("query", ENDPOINT_BASE)
const SUGGEST_ENDPOINT = new URL("suggest", ENDPOINT_BASE)

function urlWithParams(base: URL, params: URLSearchParams): URL {
    const url = new URL(base)
    url.search = params.toString()
    return url
}

export async function loadCollections(
    repositoryUrl: URL,
    signal?: AbortSignal,
): Promise<CollectionCoords<string[]> | null> {
    const [ suite, component, architecture ] = await Promise.all(
        [params.listSuites, params.listComponents, params.listArchitectures].map(
            async (getParams) => {
                const requestUrl = urlWithParams(SUGGEST_ENDPOINT, getParams(repositoryUrl))
                const response = await fetch(requestUrl, { signal })
                return await response.json()
            },
        ),
    )
    if (suite.length === 0 || component.length === 0 || architecture.length === 0) {
        return null
    } else {
        return { suite, component, architecture }
    }
}

export async function query(
    repositoryUrl: URL,
    filters: FiltersState,
    signal?: AbortSignal,
): Promise<Record<string, any>[]> {
    const requestUrl = urlWithParams(QUERY_ENDPOINT, params.query(repositoryUrl, filters))
    const response = await fetch(requestUrl, { signal })
    return await response.json()
}

export async function suggestPackageName(
    repositoryUrl: URL,
    packageNameIndex: number,
    filters: FiltersState,
    signal?: AbortSignal,
): Promise<string[]> {
    const requestUrl = urlWithParams(
        SUGGEST_ENDPOINT,
        params.suggestPackageName(repositoryUrl, packageNameIndex, filters),
    )
    const response = await fetch(requestUrl, { signal })
    const result = await response.json()
    return result
}
