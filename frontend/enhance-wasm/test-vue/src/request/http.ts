import axios, { AxiosHeaders, type AxiosRequestConfig, type AxiosResponse } from 'axios'
import * as bios from 'bios-enhance-wasm'

const apiClient = axios.create({ headers: { 'Content-Type': 'application/json' } })
const refreshPath = '/iam/cp/token/refresh'

declare module 'axios' {
    interface AxiosRequestConfig {
        biosRequest?: { original: AxiosRequestConfig, token: string, loginId: string, path: string }
        biosRetried?: boolean
    }
}

function gatewayUrl() {
    const configured = Reflect.get(window, 'Bios_serv_url') || '/'
    return new URL(configured, window.location.href)
}

apiClient.interceptors.request.use(config => {
    const url = new URL(apiClient.getUri(config), gatewayUrl())
    if (url.origin !== gatewayUrl().origin) throw new Error('Unexpected BIOS gateway origin')
    const path = url.pathname + url.search
    const method = config.method || 'get'
    const original = { ...config, url: url.href, params: undefined, headers: new AxiosHeaders(config.headers) }
    config.biosRequest = { original, token: bios.get_token(), loginId: bios.get_login_id(), path }
    const req = bios.on_before_request(method, path, config.data ?? null, config.headers.toJSON(), false)
    config.url = new URL(req.uri, url.origin).href
    config.params = undefined
    config.method = req.method
    config.data = req.body
    config.headers = new AxiosHeaders(req.headers)
    return config
})

let refreshing: Promise<void> | undefined

async function renew(failedToken: string, loginId: string) {
    const exchange = async () => {
        // Another tab may have rotated the pair while this request waited for the lock.
        bios.sync_login_session()
        if (bios.get_login_id() !== loginId) throw new Error('Login changed')
        if (bios.get_token() !== failedToken) return
        const secret = bios.get_refresh_token()
        if (!secret) throw new Error('Login required')
        const response = await apiClient.post(refreshPath, { refresh_token: secret }, { validateStatus: status => status < 500 })
        bios.sync_login_session()
        if ((response.status === 401 || response.data?.code === '401') &&
            bios.get_login_id() === loginId && bios.get_token() === failedToken) bios.clear_login_session()
        if (response.data?.code !== '200') throw new Error('Login refresh failed')
    }
    if (navigator.locks) await navigator.locks.request('bios-login-refresh', exchange)
    else await exchange()
}

async function recover(response: AxiosResponse) {
    const state = response.config.biosRequest
    if (!state?.loginId || response.config.biosRetried || state.path.split('?')[0] === refreshPath ||
        response.data?.code !== '401-gateway-cert-error' || !bios.get_refresh_token()) return
    refreshing ??= renew(state.token, state.loginId).finally(() => { refreshing = undefined })
    await refreshing
    bios.sync_login_session()
    if (state.loginId !== bios.get_login_id()) throw new Error('Login changed')
    return apiClient.request({ ...state.original, biosRetried: true })
}

apiClient.interceptors.response.use(async response => {
    if (response.data !== undefined && response.data !== '') {
        response.data = JSON.parse(bios.on_before_response(response.data, response.headers))
    }
    const state = response.config.biosRequest!
    if (response.data?.code === '200') {
        // Ignore a refresh response arriving after logout or a new login.
        if (state.path === refreshPath) bios.sync_login_session()
        if (state.path !== refreshPath || (state.loginId === bios.get_login_id() && state.token === bios.get_token())) {
            bios.on_response_success(state.original.method || 'get', state.path, response.data.data)
        }
    }
    return (await recover(response)) ?? response
}, async error => {
    if (axios.isAxiosError(error) && error.response) {
        const retried = await recover(error.response)
        if (retried) return retried
    }
    throw error
})

export default apiClient
