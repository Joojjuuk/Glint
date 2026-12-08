-- Roda um .luau exportado pelo Glint fora do Roblox, com um ambiente falso mínimo.
-- Uso: lune run tests/luau/mock.luau <caminho do .luau>
-- Saída: uma linha por fato, `chave=valor`.

local process = require("@lune/process")
local fs = require("@lune/fs")
local luau = require("@lune/luau")
local task = require("@lune/task")

local caminho = process.args[1]
assert(caminho, "falta o caminho do .luau")

local emits = {}
local instancias = {}
local destruidas = 0

local MetaInst = {}
MetaInst.__index = MetaInst

function MetaInst:Emit(n)
	local nome = self.Name or self.ClassName
	emits[nome] = (emits[nome] or 0) + n
end

function MetaInst:Destroy()
	if self._destruida then return end
	self._destruida = true
	destruidas += 1
	for _, filho in ipairs(instancias) do
		if filho.Parent == self then filho:Destroy() end
	end
	self.Parent = nil
end

-- CFrame de mentira: só posição, sem rotação. Basta para `ctx.<ancora>.CFrame * CFrame.new(x, y, z)`.
local CFrame = {}
local MetaCFrame = {}
MetaCFrame.__index = MetaCFrame
MetaCFrame.__mul = function(a, b)
	return CFrame.new(a.X + b.X, a.Y + b.Y, a.Z + b.Z)
end
function CFrame.new(x, y, z)
	return setmetatable({ X = x or 0, Y = y or 0, Z = z or 0 }, MetaCFrame)
end

local Instance = {}
function Instance.new(classe)
	local inst = setmetatable({ ClassName = classe }, MetaInst)
	table.insert(instancias, inst)
	return inst
end

-- Âncora do personagem ou o CurrentCamera: existe antes do efeito, então não entra em `instancias`.
local function ancora(nome)
	return setmetatable({ Name = nome, CFrame = CFrame.new() }, MetaInst)
end

local workspace = ancora("Workspace")
workspace.CurrentCamera = ancora("CurrentCamera")

local tweens = 0
local TweenService = {}
function TweenService:Create(obj, _info, props)
	return {
		Play = function(_self)
			for k, v in pairs(props) do obj[k] = v end
			tweens += 1
		end,
	}
end

local function construtor(nome)
	return {
		new = function(...)
			return { tipo = nome, args = { ... } }
		end,
	}
end

local Enum = setmetatable({}, {
	__index = function(_, tipo)
		return setmetatable({}, {
			__index = function(_, valor) return tipo .. "." .. valor end,
		})
	end,
})

local env = setmetatable({
	game = { GetService = function(_, nome) return nome == "TweenService" and TweenService or nil end },
	workspace = workspace,
	Instance = Instance,
	CFrame = CFrame,
	Vector3 = construtor("Vector3"),
	Vector2 = construtor("Vector2"),
	Color3 = { fromRGB = function(...) return { tipo = "Color3", args = { ... } } end },
	NumberRange = construtor("NumberRange"),
	NumberSequence = construtor("NumberSequence"),
	NumberSequenceKeypoint = construtor("NumberSequenceKeypoint"),
	ColorSequence = construtor("ColorSequence"),
	ColorSequenceKeypoint = construtor("ColorSequenceKeypoint"),
	TweenInfo = construtor("TweenInfo"),
	Enum = Enum,
	task = task,
}, { __index = _G })

local ok, erro = pcall(function()
	local fonte = fs.readFile(caminho)
	local M = luau.load(fonte, { environment = env })()
	M.play({
		root = ancora("root"),
		hand = ancora("hand"),
		["weapon.base"] = ancora("weapon.base"),
		["weapon.tip"] = ancora("weapon.tip"),
		target = ancora("target"),
		marks = { 0, 0.3 },
	})
	task.wait(2.5)
end)

local vivas = 0
for _, inst in ipairs(instancias) do
	if not inst._destruida then vivas += 1 end
end

local nomes = {}
for nome in pairs(emits) do table.insert(nomes, nome) end
table.sort(nomes)
for _, nome in ipairs(nomes) do
	print(string.format("emit.%s=%d", nome, emits[nome]))
end
print(string.format("tweens=%d", tweens))
print(string.format("criadas=%d", #instancias))
print(string.format("destruidas=%d", destruidas))
print(string.format("vivas=%d", vivas))
print("erro=" .. (ok and "nenhum" or tostring(erro)))
