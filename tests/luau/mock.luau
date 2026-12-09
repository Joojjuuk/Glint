-- Runs a .luau exported by Glint outside Roblox, with a minimal fake environment.
-- Usage: lune run tests/luau/mock.luau <path to the .luau>
-- Output: one line per fact, `key=value`.

local process = require("@lune/process")
local fs = require("@lune/fs")
local luau = require("@lune/luau")
local task = require("@lune/task")

local path = process.args[1]
assert(path, "missing the .luau path")

local emits = {}
local instances = {}
local destroyed = 0

local MetaInst = {}
MetaInst.__index = MetaInst

function MetaInst:Emit(n)
	local name = self.Name or self.ClassName
	emits[name] = (emits[name] or 0) + n
end

function MetaInst:Destroy()
	if self._destroyed then return end
	self._destroyed = true
	destroyed += 1
	for _, child in ipairs(instances) do
		if child.Parent == self then child:Destroy() end
	end
	self.Parent = nil
end

-- Fake CFrame: position only, no rotation. Enough for `ctx.<anchor>.CFrame * CFrame.new(x, y, z)`.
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
function Instance.new(class)
	local inst = setmetatable({ ClassName = class }, MetaInst)
	table.insert(instances, inst)
	return inst
end

-- Character anchor or CurrentCamera: it exists before the effect, so it is not added to `instances`.
local function anchor(name)
	return setmetatable({ Name = name, CFrame = CFrame.new() }, MetaInst)
end

local workspace = anchor("Workspace")
workspace.CurrentCamera = anchor("CurrentCamera")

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

local function constructor(name)
	return {
		new = function(...)
			return { kind = name, args = { ... } }
		end,
	}
end

local Enum = setmetatable({}, {
	__index = function(_, kind)
		return setmetatable({}, {
			__index = function(_, value) return kind .. "." .. value end,
		})
	end,
})

local env = setmetatable({
	game = { GetService = function(_, name) return name == "TweenService" and TweenService or nil end },
	workspace = workspace,
	Instance = Instance,
	CFrame = CFrame,
	Vector3 = constructor("Vector3"),
	Vector2 = constructor("Vector2"),
	Color3 = { fromRGB = function(...) return { kind = "Color3", args = { ... } } end },
	NumberRange = constructor("NumberRange"),
	NumberSequence = constructor("NumberSequence"),
	NumberSequenceKeypoint = constructor("NumberSequenceKeypoint"),
	ColorSequence = constructor("ColorSequence"),
	ColorSequenceKeypoint = constructor("ColorSequenceKeypoint"),
	TweenInfo = constructor("TweenInfo"),
	Enum = Enum,
	task = task,
}, { __index = _G })

local ok, err = pcall(function()
	local source = fs.readFile(path)
	local M = luau.load(source, { environment = env })()
	M.play({
		root = anchor("root"),
		hand = anchor("hand"),
		["weapon.base"] = anchor("weapon.base"),
		["weapon.tip"] = anchor("weapon.tip"),
		target = anchor("target"),
		marks = { 0, 0.3 },
	})
	task.wait(2.5)
end)

local alive = 0
for _, inst in ipairs(instances) do
	if not inst._destroyed then alive += 1 end
end

local names = {}
for name in pairs(emits) do table.insert(names, name) end
table.sort(names)
for _, name in ipairs(names) do
	print(string.format("emit.%s=%d", name, emits[name]))
end
print(string.format("tweens=%d", tweens))
print(string.format("created=%d", #instances))
print(string.format("destroyed=%d", destroyed))
print(string.format("alive=%d", alive))
print("error=" .. (ok and "none" or tostring(err)))
